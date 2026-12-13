//! A provenance decision as RDF: the outcome, its evidence and the facts of
//! the matched known vocabulary a renderer presents.
use {
    super::{
        canonical::CanonicalHash,
        classification::Provenance,
        registry::{KnownVersion, KnownVocabulary},
    },
    crate::publication::core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

/// The most added, removed or changed terms recorded by name; the note
/// states the full counts.
const MAX_LISTED_TERMS: usize = 200;
const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const DCT: &str = "http://purl.org/dc/terms/";
const OWL: &str = "http://www.w3.org/2002/07/owl#";
const VANN_PREFIX: &str = "http://purl.org/vocab/vann/preferredNamespacePrefix";

/// One decision about the ontology of one Data page.
pub(crate) struct ProvenanceRecord<'a> {
    pub(crate) page:       &'a NamedNode,
    pub(crate) ontology:   &'a NamedNode,
    pub(crate) provenance: &'a Provenance,
    /// The copy's canonical hash, when its content was read.
    pub(crate) hash:       Option<&'a CanonicalHash>,
}

impl ProvenanceRecord<'_> {
    /// The decision's node.
    pub(crate) fn node(page: &NamedNode) -> NamedNode {
        identity("ontology-provenance", &[page.as_str()])
    }

    /// The statements of the decision.
    pub(crate) fn quads(&self) -> Vec<Quad> {
        let node = Self::node(self.page);
        // bounded: a fixed set plus MAX_LISTED_TERMS per term list.
        let mut out = Facts::default();
        out.put(
            &node,
            iri(RDF_TYPE),
            term("OntologyProvenanceDecision"),
        );
        out.put(&node, term("provenanceOf"), self.ontology.clone());
        out.put(&node, term("decidedPage"), self.page.clone());
        out.put(
            &node,
            term("ontologyProvenance"),
            term(self.provenance.term()),
        );
        out.put(
            &node,
            term("provenanceNote"),
            text(&self.provenance.note()),
        );
        if let Some(hash) = self.hash {
            out.put(&node, term("canonicalHash"), text(hash.as_str()));
        }
        if let Some(vocabulary) = self.provenance.vocabulary() {
            out.put(
                &node,
                term("matchedVocabulary"),
                vocabulary.node.clone(),
            );
            out.vocabulary(vocabulary);
        }
        match self.provenance {
            Provenance::Authoritative { repository, .. } => {
                out.put(
                    &node,
                    term("sourceRepository"),
                    iri(repository.web_url().as_str()),
                );
            },
            Provenance::Vendored { version, .. } => {
                out.put(
                    &node,
                    term("matchedVersion"),
                    version.node.clone(),
                );
                out.version(version);
            },
            Provenance::Modified { version, diff, .. } => {
                out.put(
                    &node,
                    term("matchedVersion"),
                    version.node.clone(),
                );
                out.version(version);
                if let (Some(diff), Some(vocabulary)) =
                    (diff, self.provenance.vocabulary())
                {
                    for (property, names) in [
                        ("addedTerm", &diff.added),
                        ("removedTerm", &diff.removed),
                        ("changedTerm", &diff.changed),
                    ] {
                        for name in names.iter().take(MAX_LISTED_TERMS) {
                            out.put(
                                &node,
                                term(property),
                                iri(&format!(
                                    "{}{name}",
                                    vocabulary.namespaces[0]
                                )),
                            );
                        }
                    }
                }
            },
            Provenance::DeclaredOwn { declaration } => {
                out.put(
                    &node,
                    term("authoritativeFor"),
                    declaration.clone(),
                );
            },
            Provenance::DeclaredVendored {
                declaration, upstream_spec, ..
            } => {
                out.put(&node, term("vendored"), declaration.clone());
                if let Some(spec) = upstream_spec {
                    out.put(&node, term("upstreamSpec"), spec.clone());
                }
            },
            Provenance::Own => {},
        }
        out.0
    }
}

#[derive(Default)]
struct Facts(Vec<Quad>);

impl Facts {
    fn put(
        &mut self,
        subject: &NamedNode,
        predicate: NamedNode,
        object: impl Into<Term>,
    ) {
        self.0.push(Quad::new(
            subject.clone(),
            predicate,
            object,
            GraphName::DefaultGraph,
        ));
    }

    /// The facts of the vocabulary a renderer presents.
    fn vocabulary(&mut self, vocabulary: &KnownVocabulary) {
        let node = &vocabulary.node;
        self.put(node, iri(RDF_TYPE), term("KnownVocabulary"));
        self.put(node, iri(RDFS_LABEL), text(&vocabulary.label));
        for ontology in &vocabulary.ontologies {
            self.put(node, term("knownOntology"), ontology.clone());
        }
        self.put(node, iri(VANN_PREFIX), text(&vocabulary.prefix));
        self.put(
            node,
            term("specificationDocument"),
            vocabulary.specification.clone(),
        );
        self.put(
            node,
            iri(&format!("{DCT}license")),
            vocabulary.license.clone(),
        );
        let publisher = identity("known-vocabulary-publisher", &[
            &vocabulary.publisher
        ]);
        self.put(
            node,
            iri(&format!("{DCT}publisher")),
            publisher.clone(),
        );
        self.put(
            &publisher,
            iri(RDFS_LABEL),
            text(&vocabulary.publisher),
        );
        if let Some(template) = &vocabulary.anchor_template {
            self.put(node, term("termAnchorTemplate"), text(template));
        }
        if let Some(source) = &vocabulary.authoritative {
            self.put(
                node,
                term("authoritativeSource"),
                iri(source.web_url().as_str()),
            );
        }
        if let Some(family) = &vocabulary.family {
            self.put(node, term("vocabularyFamily"), family.clone());
        }
    }

    fn version(&mut self, version: &KnownVersion) {
        let node = &version.node;
        self.put(
            node,
            iri(RDF_TYPE),
            term("KnownVocabularyVersion"),
        );
        self.put(
            node,
            iri(&format!("{OWL}versionInfo")),
            text(&version.label),
        );
        if let Some(version_iri) = &version.version_iri {
            self.put(
                node,
                iri(&format!("{OWL}versionIRI")),
                version_iri.clone(),
            );
        }
        if let Some(issued) = &version.issued {
            self.put(
                node,
                iri(&format!("{DCT}issued")),
                Literal::new_typed_literal(
                    issued,
                    iri("http://www.w3.org/2001/XMLSchema#date"),
                ),
            );
        }
    }
}

fn iri(value: &str) -> NamedNode { NamedNode::new_unchecked(value) }
fn text(value: &str) -> Literal { Literal::new_simple_literal(value) }
