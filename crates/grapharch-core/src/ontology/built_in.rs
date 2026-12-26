//! What the ontology files in the program define.
use {
    super::{FILES, IRI},
    crate::namespace::{NAMESPACE, RDF_TYPE},
    anyhow::{Context, Result},
    grapharch_rdf_io::rdf::RdfDocument,
    oxrdf::{NamedOrBlankNode, Quad, Term},
    std::collections::HashSet,
    tokio::sync::OnceCell,
};

const ONTOLOGY_TYPES: [&str; 2] = [
    "http://www.w3.org/2002/07/owl#Ontology",
    "http://www.w3.org/2004/02/skos/core#ConceptScheme",
];
/// The namespaces of the two oldest files, which have names of their own.
const OLDER_NAMESPACES: [&str; 2] = [
    "https://ekgf.org/ontology/GraphArch/documentation#",
    "https://ekgf.org/taxonomy/GraphArch#",
];

/// The definitions in the program. They alone say what a GraphArch term
/// means; a repository uses the terms and never defines them.
#[derive(Debug)]
pub struct BuiltIn {
    /// The ontologies and concept schemes the files declare.
    // bounded: the files in the program, like the subjects.
    ontologies: HashSet<String>,
    /// Every IRI the files describe, a few of them not GraphArch's own.
    subjects:   HashSet<String>,
}

impl BuiltIn {
    /// The definitions of this release, read once.
    pub async fn shipped() -> Result<&'static Self> {
        static SHIPPED: OnceCell<BuiltIn> = OnceCell::const_new();
        SHIPPED.get_or_try_init(Self::read).await
    }

    async fn read() -> Result<Self> {
        let mut built_in = Self {
            ontologies: HashSet::new(),
            subjects:   HashSet::new(),
        };
        for file in FILES {
            let mut statements =
                RdfDocument::turtle(file.text(), IRI).reader()?;
            while let Some(quad) = statements
                .next_quad()
                .await
                .with_context(|| format!("read {}", file.source()))?
            {
                let NamedOrBlankNode::NamedNode(subject) = &quad.subject else {
                    continue;
                };
                if Self::types_ontology(&quad) {
                    built_in.ontologies.insert(subject.as_str().to_owned());
                }
                built_in.subjects.insert(subject.as_str().to_owned());
            }
        }
        Ok(built_in)
    }

    fn types_ontology(quad: &Quad) -> bool {
        quad.predicate.as_str() == RDF_TYPE &&
            matches!(&quad.object, Term::NamedNode(class)
                if ONTOLOGY_TYPES.contains(&class.as_str()))
    }

    /// Whether `quad` declares one of GraphArch's own ontologies, or says
    /// that a file is part of the GraphArch ontology, as each file that
    /// declares none does.
    pub(super) fn declared_by(&self, quad: &Quad) -> bool {
        let NamedOrBlankNode::NamedNode(subject) = &quad.subject else {
            return false;
        };
        (Self::types_ontology(quad) &&
            self.ontologies.contains(subject.as_str())) ||
            (quad.predicate.as_str() == "http://purl.org/dc/terms/isPartOf" &&
                Self::beneath(subject.as_str()) &&
                matches!(&quad.object, Term::NamedNode(whole)
                    if whole.as_str() == IRI))
    }

    /// Whether `iri` names something beneath the IRI of the ontology, such
    /// as a catalogue or a known vocabulary.
    fn beneath(iri: &str) -> bool {
        iri.strip_prefix(IRI)
            .is_some_and(|rest| rest.starts_with('/'))
    }

    /// Whether the files describe `iri`, be it GraphArch's own or not.
    pub(super) fn describes(&self, iri: &str) -> bool {
        self.subjects.contains(iri) || Self::beneath(iri)
    }

    /// Whether `iri` is GraphArch's own and one of the files defines it.
    pub fn defines(&self, iri: &str) -> bool {
        self.subjects.contains(iri) &&
            (iri == IRI ||
                iri.starts_with(NAMESPACE) ||
                Self::beneath(iri) ||
                OLDER_NAMESPACES
                    .iter()
                    .any(|namespace| iri.starts_with(namespace)))
    }

    /// Whether `iri` names something of GraphArch's own that a copy of its
    /// files describes, also when this release no longer does.
    pub(super) fn owns(&self, iri: &str) -> bool {
        self.defines(iri) || Self::beneath(iri)
    }
}
