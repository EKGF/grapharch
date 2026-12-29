//! Which properties the ontologies of a site use in their logic, where an
//! annotation property cannot be: in a restriction, a key, a chain or
//! another axiom about object and data properties.
use {
    super::vocabulary_terms::{OWL, RDF, RDFS, is_reserved},
    iri_rfc3987::Iri,
    rdf_structural_model::{BlankNodeId, Subject, Term, Triple},
    std::collections::{HashMap, HashSet},
};

/// The OWL terms that relate object and data properties only.
const RELATING: [&str; 5] = [
    "onProperty",
    "inverseOf",
    "equivalentProperty",
    "propertyDisjointWith",
    "assertionProperty",
];

/// The OWL terms whose value is a list of object and data properties.
const LISTING: [&str; 3] = ["propertyChainAxiom", "hasKey", "onProperties"];

/// The classes that say how an object or data property behaves. They don't
/// say which of the two it is.
const CHARACTERISTICS: [&str; 7] = [
    "FunctionalProperty",
    "InverseFunctionalProperty",
    "ReflexiveProperty",
    "IrreflexiveProperty",
    "SymmetricProperty",
    "AsymmetricProperty",
    "TransitiveProperty",
];

/// The logic observed across the published ontologies.
#[derive(Default)]
pub(crate) struct PropertyLogic {
    // bounded: one entry per property, never one per statement.
    used:           HashSet<Box<str>>,
    /// The properties with a domain or a range, which an annotation property
    /// can have too.
    // bounded: as `used`.
    ranged: HashSet<Box<str>>,
    /// Each property with those it is a sub-property or super-property of.
    // bounded: one entry per pair of properties.
    sub_properties: HashMap<Box<str>, Vec<Iri<String>>>,
}

impl PropertyLogic {
    /// Whether an axiom uses `property` as an object or data property.
    pub(crate) fn uses(&self, property: &Iri<String>) -> bool {
        self.used.contains(property.as_str())
    }

    /// Whether `property` has a domain or a range.
    pub(crate) fn has_domain_or_range(&self, property: &Iri<String>) -> bool {
        self.ranged.contains(property.as_str())
    }

    /// The properties that `property` is a sub-property or super-property of.
    pub(crate) fn related(&self, property: &Iri<String>) -> &[Iri<String>] {
        self.sub_properties
            .get(property.as_str())
            .map_or(&[], Vec::as_slice)
    }

    fn relate(&mut self, property: &Iri<String>) {
        if !is_reserved(property) {
            self.used.insert(property.as_str().into());
        }
    }
}

/// Reads the logic of one ontology into that of the site.
pub(crate) struct LogicReader<'a> {
    site:     &'a mut PropertyLogic,
    /// The first member of each node of a list, and the next node.
    // bounded: the statements of one collected source, which is capped at
    // its byte limit.
    firsts: HashMap<BlankNodeId, Iri<String>>,
    // bounded: as `firsts`.
    rests:    HashMap<BlankNodeId, BlankNodeId>,
    /// The lists of properties.
    // bounded: as `firsts`.
    lists: Vec<BlankNodeId>,
    /// The lists of members, by the node that has them.
    // bounded: as `firsts`.
    members: Vec<(BlankNodeId, BlankNodeId)>,
    /// The nodes whose members are disjoint properties.
    // bounded: as `firsts`.
    disjoint: HashSet<BlankNodeId>,
}

impl<'a> LogicReader<'a> {
    pub(crate) fn new(site: &'a mut PropertyLogic) -> Self {
        Self {
            site,
            firsts: HashMap::new(),
            rests: HashMap::new(),
            lists: Vec::new(),
            members: Vec::new(),
            disjoint: HashSet::new(),
        }
    }

    /// Observe one statement of the ontology.
    pub(crate) fn observe(&mut self, triple: &Triple) {
        let predicate = triple.predicate().as_str();
        if let Some(name) = predicate.strip_prefix(OWL) {
            self.observe_owl(name, triple);
        } else if let Some(name) = predicate.strip_prefix(RDFS) {
            self.observe_rdfs(name, triple);
        } else if let Some(name) = predicate.strip_prefix(RDF) {
            self.observe_rdf(name, triple);
        }
    }

    fn observe_owl(&mut self, name: &str, triple: &Triple) {
        if RELATING.contains(&name) {
            if let Subject::Iri(subject) = triple.subject() {
                self.site.relate(subject);
            }
            if let Term::Iri(object) = triple.object() {
                self.site.relate(object);
            }
            return;
        }
        let Term::BlankNode(list) = triple.object() else {
            return
        };
        if LISTING.contains(&name) {
            self.lists.push(list.clone());
            if name == "propertyChainAxiom" &&
                let Subject::Iri(subject) = triple.subject()
            {
                self.site.relate(subject);
            }
        } else if name == "members" &&
            let Subject::BlankNode(node) = triple.subject()
        {
            self.members.push((node.clone(), list.clone()));
        }
    }

    fn observe_rdfs(&mut self, name: &str, triple: &Triple) {
        let Subject::Iri(subject) = triple.subject() else {
            return
        };
        match (name, triple.object()) {
            ("domain" | "range", _) => {
                self.site.ranged.insert(subject.as_str().into());
            },
            ("subPropertyOf", Term::Iri(object)) => {
                for (one, other) in [(subject, object), (object, subject)] {
                    let related = self
                        .site
                        .sub_properties
                        .entry(one.as_str().into())
                        .or_default();
                    if !related.contains(other) {
                        related.push(other.clone());
                    }
                }
            },
            _ => {},
        }
    }

    fn observe_rdf(&mut self, name: &str, triple: &Triple) {
        match (name, triple.subject(), triple.object()) {
            ("first", Subject::BlankNode(node), Term::Iri(member)) => {
                self.firsts.insert(node.clone(), member.clone());
            },
            ("rest", Subject::BlankNode(node), Term::BlankNode(next)) => {
                self.rests.insert(node.clone(), next.clone());
            },
            ("type", subject, Term::Iri(class)) => {
                let Some(class) = class.as_str().strip_prefix(OWL) else {
                    return
                };
                match subject {
                    Subject::Iri(property)
                        if CHARACTERISTICS.contains(&class) =>
                    {
                        self.site.relate(property);
                    },
                    Subject::BlankNode(node)
                        if class == "AllDisjointProperties" =>
                    {
                        self.disjoint.insert(node.clone());
                    },
                    _ => {},
                }
            },
            _ => {},
        }
    }

    /// Read the lists of properties, once every statement is observed.
    pub(crate) fn finish(mut self) {
        for (node, list) in std::mem::take(&mut self.members) {
            if self.disjoint.contains(&node) {
                self.lists.push(list);
            }
        }
        while let Some(node) = self.lists.pop() {
            if let Some(member) = self.firsts.remove(&node) {
                self.site.relate(&member);
            }
            // Each node is left once, so also a list that ends in itself
            // has an end.
            self.lists.extend(self.rests.remove(&node));
        }
    }
}
