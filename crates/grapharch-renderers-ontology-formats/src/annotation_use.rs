//! Which well-known annotation properties an RDF ontology uses as
//! annotations without declaring them. OWL 2 types a property by its
//! declaration, so the OWL 2 formats can only be written with one.
use {
    super::declarations::OntologyDeclarations,
    iri_rfc3987::Iri,
    owl_rdf_mapping::{DeclaredKinds, vocabulary::VocabularyTable},
    owl_structural_model::EntityKind,
    rdf_structural_model::{BlankNodeId, Subject, Term, Triple},
    std::collections::{BTreeMap, HashMap, HashSet},
};

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const RDF_FIRST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
const SUB_PROPERTY: &str = "http://www.w3.org/2000/01/rdf-schema#subPropertyOf";
const OWL: &str = "http://www.w3.org/2002/07/owl#";

/// The local names of the OWL terms that only object and data properties
/// are related by.
const LOGICAL: [&str; 6] = [
    "onProperty",
    "inverseOf",
    "equivalentProperty",
    "propertyDisjointWith",
    "propertyChainAxiom",
    "assertionProperty",
];

/// The classes whose instances carry nothing but annotations.
const ANNOTATED: [&str; 3] = ["Ontology", "Axiom", "Annotation"];

/// The resource a property is used on, without its position in a statement.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Node {
    Iri(Box<str>),
    Blank(BlankNodeId),
}

impl Node {
    fn of_subject(subject: &Subject) -> Option<Self> {
        match subject {
            Subject::Iri(iri) => Some(Self::Iri(iri.as_str().into())),
            Subject::BlankNode(node) => Some(Self::Blank(node.clone())),
            _ => None,
        }
    }
}

/// One use of a well-known annotation property.
struct Use {
    subject: Node,
    /// The value, when it is a blank node: what describes the value of an
    /// annotation is an annotation too.
    value:   Option<BlankNodeId>,
}

/// The statements of one ontology that decide how it uses the well-known
/// annotation properties.
pub(crate) struct AnnotationUse<'a> {
    site:           &'a OntologyDeclarations,
    /// What this ontology declares itself.
    own:            VocabularyTable,
    // bounded: the statements of one collected source, which is capped at
    // its byte limit.
    uses:           BTreeMap<Box<str>, (Iri<String>, Vec<Use>)>,
    // bounded: as `uses`.
    annotated:      HashSet<Node>,
    /// Properties related as only object and data properties are.
    // bounded: as `uses`.
    logical: HashSet<Box<str>>,
    // bounded: as `uses`.
    sub_properties: Vec<(Iri<String>, Iri<String>)>,
}

impl<'a> AnnotationUse<'a> {
    pub(crate) fn new(site: &'a OntologyDeclarations) -> Self {
        Self {
            site,
            own: VocabularyTable::new(),
            uses: BTreeMap::new(),
            annotated: HashSet::new(),
            logical: HashSet::new(),
            sub_properties: Vec::new(),
        }
    }

    /// Observe one statement of the ontology.
    pub(crate) fn observe(&mut self, triple: &Triple) {
        self.own.observe(triple);
        let Some(subject) = Node::of_subject(triple.subject()) else {
            return;
        };
        let predicate = triple.predicate();
        if self.site.is_known_annotation(predicate) {
            let value = match triple.object() {
                Term::BlankNode(node) => Some(node.clone()),
                _ => None,
            };
            self.uses
                .entry(predicate.as_str().into())
                .or_insert_with(|| (predicate.clone(), Vec::new()))
                .1
                .push(Use { subject, value });
            return;
        }
        let Term::Iri(object) = triple.object() else {
            return
        };
        match predicate.as_str() {
            RDF_TYPE => {
                if object
                    .as_str()
                    .strip_prefix(OWL)
                    .is_some_and(|class| ANNOTATED.contains(&class))
                {
                    self.annotated.insert(subject);
                }
            },
            RDF_FIRST => self.relate(object),
            SUB_PROPERTY => {
                if let Subject::Iri(sub) = triple.subject() {
                    self.sub_properties.push((sub.clone(), object.clone()));
                }
            },
            other => {
                if other
                    .strip_prefix(OWL)
                    .is_some_and(|name| LOGICAL.contains(&name))
                {
                    self.relate(object);
                    if let Subject::Iri(subject) = triple.subject() {
                        self.relate(subject);
                    }
                }
            },
        }
    }

    fn relate(&mut self, property: &Iri<String>) {
        if self.site.is_known_annotation(property) {
            self.logical.insert(property.as_str().into());
        }
    }

    /// Every kind `entity` is declared as, by this ontology or another.
    pub(crate) fn kinds(&self, entity: &Iri<String>) -> DeclaredKinds {
        self.own.kinds(entity).union(self.site.kinds(entity))
    }

    /// The well-known annotation properties nothing declares and this
    /// ontology uses as annotations: of an ontology, an axiom, a class, a
    /// property or a datatype, or of the value of such an annotation. A use
    /// on an individual alone could as well be an assertion about it, so it
    /// decides nothing unless the vocabulary itself declares the property as
    /// an annotation property. And a property that is also related as an object
    /// or data property is left alone.
    pub(crate) fn undeclared(&self) -> Vec<Iri<String>> {
        let candidates = self
            .uses
            .iter()
            .filter(|(name, (property, _))| {
                self.kinds(property) == DeclaredKinds::empty() &&
                    !self.logical.contains(*name) &&
                    !self.is_sub_property_of_logical(property)
            })
            .map(|(_, (property, uses))| (property, uses))
            .collect::<Vec<_>>();
        // The candidates used on each blank node. bounded: as `uses`.
        let mut on_blank: HashMap<&BlankNodeId, Vec<usize>> = HashMap::new();
        // The candidates that are annotations, and those whose values are
        // still to be followed.
        let mut annotates = vec![false; candidates.len()];
        let mut pending = Vec::new();
        for (index, (property, uses)) in candidates.iter().enumerate() {
            let declared = self.site.is_declared_annotation(property);
            for one in uses.iter() {
                if let Node::Blank(node) = &one.subject {
                    on_blank.entry(node).or_default().push(index);
                }
                if !annotates[index] &&
                    (declared || self.is_annotated(&one.subject))
                {
                    annotates[index] = true;
                    pending.push(index);
                }
            }
        }
        while let Some(index) = pending.pop() {
            let values = candidates[index]
                .1
                .iter()
                .filter_map(|one| one.value.as_ref());
            for value in values {
                for &described in on_blank.get(value).into_iter().flatten() {
                    if !annotates[described] {
                        annotates[described] = true;
                        pending.push(described);
                    }
                }
            }
        }
        candidates
            .into_iter()
            .zip(annotates)
            .filter(|(_, annotates)| *annotates)
            .map(|((property, _), _)| property.clone())
            .collect()
    }

    /// Whether what is stated of `node` with an annotation property can only
    /// be an annotation.
    fn is_annotated(&self, node: &Node) -> bool {
        if self.annotated.contains(node) {
            return true;
        }
        let Node::Iri(iri) = node else { return false };
        Iri::parse(iri).is_ok_and(|iri| {
            self.kinds(&iri.to_owned()).difference(
                DeclaredKinds::empty().with(EntityKind::NamedIndividual),
            ) != DeclaredKinds::empty()
        })
    }

    fn is_sub_property_of_logical(&self, property: &Iri<String>) -> bool {
        self.sub_properties
            .iter()
            .filter_map(|(sub, sup)| {
                (sub == property)
                    .then_some(sup)
                    .or_else(|| (sup == property).then_some(sub))
            })
            .any(|other| {
                self.kinds(other).intersection(
                    DeclaredKinds::empty()
                        .with(EntityKind::ObjectProperty)
                        .with(EntityKind::DataProperty),
                ) != DeclaredKinds::empty()
            })
    }
}
