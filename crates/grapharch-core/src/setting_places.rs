//! Which resources each setting of the GraphArch vocabulary is for. The
//! domains of the vocabulary say so.
use {
    crate::{namespace::NAMESPACE, ontology},
    anyhow::{Context, Result, bail},
    grapharch_rdf_io::rdf::RdfDocument,
    oxrdf::{
        NamedNode,
        NamedOrBlankNode,
        Term,
        vocab::{rdf, rdfs},
    },
    std::collections::{BTreeMap, BTreeSet},
    tokio::sync::OnceCell,
};

const UNION_OF: &str = "http://www.w3.org/2002/07/owl#unionOf";

/// The classes that each property of the vocabulary is for.
#[derive(Debug, Default)]
pub struct SettingPlaces {
    // bounded: the compile-time vocabulary, independent of any corpus.
    domains: BTreeMap<NamedNode, Vec<NamedNode>>,
    // bounded: the compile-time vocabulary.
    parents: BTreeMap<NamedNode, BTreeSet<NamedNode>>,
}

impl SettingPlaces {
    /// Those of the vocabulary this release ships, read once.
    pub async fn shipped() -> Result<&'static Self> {
        static SHIPPED: OnceCell<SettingPlaces> = OnceCell::const_new();
        SHIPPED.get_or_try_init(Self::read).await
    }

    async fn read() -> Result<Self> {
        let mut places = Self::default();
        for file in ontology::FILES {
            places
                .add(file.text())
                .await
                .with_context(|| format!("domains in {}", file.name()))?;
        }
        Ok(places)
    }

    /// Add the domains and subclasses that `text` declares.
    async fn add(&mut self, text: &str) -> Result<()> {
        let mut lists = Lists::default();
        let mut stated = Vec::new(); // bounded: the compile-time vocabulary.
        let mut statements =
            RdfDocument::turtle(text, ontology::IRI).reader()?;
        while let Some(quad) = statements.next_quad().await? {
            if let NamedOrBlankNode::NamedNode(subject) = &quad.subject {
                if quad.predicate == rdfs::DOMAIN {
                    stated.push((subject.clone(), quad.object));
                } else if quad.predicate == rdfs::SUB_CLASS_OF &&
                    let Term::NamedNode(parent) = quad.object
                {
                    self.parents
                        .entry(subject.clone())
                        .or_default()
                        .insert(parent);
                }
            } else {
                lists.add(quad);
            }
        }
        for (property, domain) in stated {
            let classes = lists
                .classes(&domain)
                .with_context(|| format!("the domain of {property}"))?;
            self.domains.entry(property).or_default().extend(classes);
        }
        Ok(())
    }

    /// The classes whose resources `property` is for, unless it is for any
    /// resource.
    pub fn of(&self, property: &NamedNode) -> Option<&[NamedNode]> {
        self.domains
            .get(property)
            .filter(|classes| {
                !classes.iter().any(|class| *class == rdfs::RESOURCE)
            })
            .map(Vec::as_slice)
    }

    /// Whether `property` can be a setting of a resource with these
    /// `classes`. A property that has no domain can be one of any resource.
    pub fn allow<'a>(
        &self,
        property: &NamedNode,
        classes: impl IntoIterator<Item = &'a NamedNode>,
    ) -> bool {
        self.of(property).is_none_or(|domain| {
            classes.into_iter().any(|class| self.is_a(class, domain))
        })
    }

    /// Whether `class` is one of `classes` or beneath one.
    pub fn is_a(&self, class: &NamedNode, classes: &[NamedNode]) -> bool {
        let mut open = vec![class]; // bounded: the vocabulary's classes.
        let mut seen = BTreeSet::new(); // bounded: the vocabulary's classes.
        while let Some(class) = open.pop() {
            if classes.contains(class) {
                return true;
            }
            if seen.insert(class) {
                open.extend(self.parents.get(class).into_iter().flatten());
            }
        }
        false
    }

    /// `iri` as a message names it.
    pub fn name(iri: &NamedNode) -> String {
        match iri.as_str().strip_prefix(NAMESPACE) {
            Some(local) => format!("ga:{local}"),
            None => iri.to_string(),
        }
    }
}

/// The class expressions of one vocabulary file.
#[derive(Default)]
struct Lists {
    // bounded: the compile-time vocabulary.
    links: BTreeMap<(String, String), Term>,
}

impl Lists {
    fn add(&mut self, quad: oxrdf::Quad) {
        self.links.insert(
            (
                quad.subject.to_string(),
                quad.predicate.into_string(),
            ),
            quad.object,
        );
    }

    fn link(&self, node: &Term, predicate: &str) -> Result<&Term> {
        self.links
            .get(&(node.to_string(), predicate.to_owned()))
            .with_context(|| format!("{node} has no {predicate}"))
    }

    /// The classes of `domain`: one, or the members of a union.
    fn classes(&self, domain: &Term) -> Result<Vec<NamedNode>> {
        if let Term::NamedNode(class) = domain {
            return Ok(vec![class.clone()]);
        }
        let mut classes = Vec::new(); // bounded: the compile-time vocabulary.
        let mut rest = self.link(domain, UNION_OF)?;
        while !matches!(rest, Term::NamedNode(end) if *end == rdf::NIL) {
            let Term::NamedNode(class) =
                self.link(rest, rdf::FIRST.as_str())?
            else {
                bail!("a union has a member that is no named class")
            };
            classes.push(class.clone());
            rest = self.link(rest, rdf::REST.as_str())?;
        }
        Ok(classes)
    }
}

#[cfg(test)]
mod tests {
    use {super::*, crate::namespace::term};

    const SHACL: &str = "http://www.w3.org/ns/shacl#";

    #[tokio::test]
    async fn a_setting_is_for_the_classes_of_its_domain() -> Result<()> {
        let places = SettingPlaces::shipped().await?;
        for (property, class, allowed) in [
            ("theme", "Profile", true),
            // A site overlay is a profile.
            ("theme", "SiteOverlay", true),
            ("theme", "Project", false),
            ("footerText", "Target", true),
            ("footerText", "Profile", false),
            ("edition", "Project", true),
            ("edition", "Target", false),
            // For any resource.
            ("collector", "Project", true),
            // Has no domain.
            ("contentRevision", "Target", true),
        ] {
            assert_eq!(
                places.allow(&term(property), [&term(class)]),
                allowed,
                "ga:{property} on a ga:{class}"
            );
        }
        Ok(())
    }

    /// A domain that leaves out a class would refuse a setting that GraphArch
    /// does read there. The shapes name many of those classes.
    #[tokio::test]
    async fn a_shape_constrains_only_settings_of_its_class() -> Result<()> {
        let places = SettingPlaces::shipped().await?;
        let mut checked = 0;
        for file in ontology::FILES {
            let mut classes = Vec::new();
            let mut properties = Vec::new();
            let mut paths = BTreeMap::new();
            let mut statements =
                RdfDocument::turtle(file.text(), ontology::IRI).reader()?;
            while let Some(quad) = statements.next_quad().await? {
                let subject = quad.subject.to_string();
                match quad.predicate.as_str().strip_prefix(SHACL) {
                    Some("targetClass") => classes.push((subject, quad.object)),
                    Some("property") => {
                        properties.push((subject, quad.object.to_string()));
                    },
                    Some("path") => {
                        paths.insert(subject, quad.object);
                    },
                    _ => {},
                }
            }
            for (shape, class) in &classes {
                let Term::NamedNode(class) = class else {
                    continue
                };
                for (_, node) in properties.iter().filter(|(of, _)| of == shape)
                {
                    if let Some(Term::NamedNode(property)) = paths.get(node) {
                        checked += 1;
                        assert!(
                            places.allow(property, [class]),
                            "{} on a {}",
                            SettingPlaces::name(property),
                            SettingPlaces::name(class)
                        );
                    }
                }
            }
        }
        assert!(checked > 100, "only {checked} settings");
        Ok(())
    }
}
