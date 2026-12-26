//! An RDF file can hold GraphArch configuration beside other data. A build
//! reads the first as configuration and publishes the second, so each is
//! collected on its own.
use {
    crate::blank_nodes::BlankNodes,
    grapharch_core::namespace::{NAMESPACE, RDF_TYPE},
    oxrdf::{NamedNode, NamedOrBlankNode, Quad, Term},
    std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    },
};

/// The resources of one file by a name that does not depend on the reader:
/// blank nodes are named in the order in which they are met.
struct Names(BlankNodes);

impl Names {
    fn new() -> Self { Self(BlankNodes::new("part", "", "", "")) }

    fn name(&mut self, quad: &Quad) -> (NamedNode, Term) {
        let quad = self.0.normalize(quad.clone());
        let NamedOrBlankNode::NamedNode(subject) = quad.subject else {
            unreachable!("normalizing names every blank node")
        };
        (subject, quad.object)
    }
}

/// What a file states about one of its subjects.
#[derive(Default)]
struct Subject {
    /// It has a type of the GraphArch vocabulary.
    configuration: bool,
    /// It has a type of another vocabulary.
    typed:         bool,
    /// It has a property of the GraphArch vocabulary.
    configured:    bool,
    // bounded: the statements of one budgeted RDF file.
    links:         BTreeSet<NamedNode>,
    // bounded: as above.
    values:        BTreeSet<NamedNode>,
}

impl Subject {
    fn is_configuration(&self) -> bool {
        self.configuration || (self.configured && !self.typed)
    }
}

/// Finds the subjects of one file that are GraphArch configuration.
pub struct PartReader {
    names:    Names,
    // bounded: the subjects of one budgeted RDF file.
    subjects: BTreeMap<NamedNode, Subject>,
}

impl Default for PartReader {
    fn default() -> Self {
        Self { names: Names::new(), subjects: BTreeMap::new() }
    }
}

impl PartReader {
    /// Observe the next statement of the file.
    pub fn observe(&mut self, quad: &Quad) {
        let (name, object) = self.names.name(quad);
        let subject = self.subjects.entry(name).or_default();
        let ours = quad.predicate.as_str().starts_with(NAMESPACE);
        if quad.predicate.as_str() == RDF_TYPE {
            if matches!(&object, Term::NamedNode(class)
                if class.as_str().starts_with(NAMESPACE))
            {
                subject.configuration = true;
            } else {
                subject.typed = true;
            }
            return;
        }
        subject.configured |= ours;
        if let Term::NamedNode(object) = object {
            if ours {
                subject.values.insert(object);
            } else {
                subject.links.insert(object);
            }
        }
    }

    /// The configuration, when the file describes something else too.
    /// Configuration is every resource of a GraphArch class, what such a
    /// resource names with a GraphArch property, such as its publisher, and
    /// the resources of the file that are linked with that.
    pub fn finish(self) -> Option<Configuration> {
        // Which subjects name a subject, whatever the property.
        let mut named_by: BTreeMap<&NamedNode, Vec<&NamedNode>> =
            BTreeMap::new(); // bounded: `self.subjects`.
        for (name, subject) in &self.subjects {
            for object in &subject.links {
                named_by.entry(object).or_default().push(name);
            }
        }
        let mut found: BTreeSet<&NamedNode> = BTreeSet::new(); // bounded: `self.subjects`.
        // Whether to also follow the links of a subject.
        let mut open: Vec<(&NamedNode, bool)> = self
            .subjects
            .iter()
            .filter(|(_, subject)| subject.is_configuration())
            .map(|(name, _)| (name, false))
            .collect(); // bounded: `self.subjects`.
        while let Some((name, linked)) = open.pop() {
            let Some(subject) = self.subjects.get(name) else {
                continue;
            };
            if !found.insert(name) {
                continue;
            }
            open.extend(subject.values.iter().map(|value| (value, true)));
            if linked {
                open.extend(subject.links.iter().map(|link| (link, true)));
                open.extend(
                    named_by
                        .get(name)
                        .into_iter()
                        .flatten()
                        .map(|name| (*name, true)),
                );
            }
        }
        (found.len() < self.subjects.len()).then(|| {
            Configuration(Arc::new(found.into_iter().cloned().collect()))
        })
    }
}

/// The subjects of one file that are GraphArch configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Configuration(
    // bounded: the subjects of one budgeted RDF file.
    Arc<BTreeSet<NamedNode>>,
);

/// The part of a file that is collected.
#[derive(Clone, Debug)]
pub enum SourcePart {
    /// Only its GraphArch configuration.
    Configuration(Configuration),
    /// Everything except its GraphArch configuration.
    Content(Configuration),
}

/// Selects the statements of a [`SourcePart`], in the order of the file.
pub(crate) struct PartFilter {
    names: Names,
    part:  SourcePart,
}

impl PartFilter {
    pub(crate) fn new(part: SourcePart) -> Self {
        Self { names: Names::new(), part }
    }

    pub(crate) fn accepts(&mut self, quad: &Quad) -> bool {
        let (subject, _) = self.names.name(quad);
        match &self.part {
            SourcePart::Configuration(found) => found.0.contains(&subject),
            SourcePart::Content(found) => !found.0.contains(&subject),
        }
    }
}

#[cfg(test)]
mod tests {
    use {super::*, grapharch_core::namespace::term, oxrdf::BlankNode};

    fn node(name: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("urn:{name}"))
    }

    fn typed(name: &str, class: NamedNode) -> Quad {
        quad(
            node(name),
            NamedNode::new_unchecked(RDF_TYPE),
            class,
        )
    }

    fn quad(
        subject: impl Into<NamedOrBlankNode>,
        predicate: NamedNode,
        object: impl Into<Term>,
    ) -> Quad {
        Quad::new(
            subject,
            predicate,
            object,
            oxrdf::GraphName::DefaultGraph,
        )
    }

    /// The subjects of `file` that `part` selects, by position.
    fn selected(
        file: &[Quad],
        part: impl Fn(Configuration) -> SourcePart,
    ) -> Option<Vec<usize>> {
        let mut reader = PartReader::default();
        file.iter().for_each(|quad| reader.observe(quad));
        let mut filter = PartFilter::new(part(reader.finish()?));
        Some(
            file.iter()
                .enumerate()
                .filter(|(_, quad)| filter.accepts(quad))
                .map(|(position, _)| position)
                .collect(), // bounded: a test's statements.
        )
    }

    #[test]
    fn a_file_of_configuration_has_one_part() {
        let publisher = [
            typed("project", term("Project")),
            quad(
                node("project"),
                term("publisher"),
                node("authority"),
            ),
            typed("authority", node("Organization")),
            quad(node("authority"), term("slug"), node("x")),
            quad(node("authority"), node("address"), node("office")),
            typed("office", node("Address")),
        ];
        assert_eq!(selected(&publisher, SourcePart::Content), None);
    }

    #[test]
    fn data_beside_a_project_is_content() {
        // A reader may name the same blank node differently each time.
        let link = BlankNode::default();
        let file = [
            typed("project", term("Project")),
            quad(node("project"), term("footerGroup"), link.clone()),
            quad(link, term("order"), node("one")),
            quad(node("project"), node("about"), node("berth")),
            typed("berth", node("Class")),
            quad(BlankNode::default(), node("part"), node("berth")),
        ];
        assert_eq!(
            selected(&file, SourcePart::Content),
            Some(vec![4, 5])
        );
        assert_eq!(
            selected(&file, SourcePart::Configuration),
            Some(vec![0, 1, 2, 3])
        );
    }

    #[test]
    fn an_ontology_with_a_slug_is_content() {
        let file = [
            typed("project", term("Project")),
            typed("harbour", node("Ontology")),
            quad(node("harbour"), term("slug"), node("x")),
        ];
        assert_eq!(
            selected(&file, SourcePart::Content),
            Some(vec![1, 2])
        );
    }
}
