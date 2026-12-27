//! The blank node labels of one ontology, in the form every serialization
//! accepts.
use {
    super::source::OntologySource,
    anyhow::Result,
    iri_rfc3987::Iri,
    rdf_structural_model::{BlankNodeId, Quad, Subject, Term, Triple},
};

/// What the readers' own labels of unlabelled nodes start with. No document
/// can write such a label, and neither can the OWL 2 writers.
const GENERATED: &str = "[]";

/// What the published labels of unlabelled nodes start with.
const ANONYMOUS: &str = "anon";

impl OntologySource<'_> {
    /// `quad` with labels the OWL 2 syntaxes can write. Different labels
    /// stay different: a label of the document's own that starts like a
    /// published one is set apart from it.
    pub(crate) fn writable(&self, quad: Quad) -> Result<Quad> {
        let (triple, graph) = quad.into_parts();
        Ok(Quad::new(
            self.relabelled(triple, |node| {
                let label = node.label();
                let label = if let Some(number) = label.strip_prefix(GENERATED)
                {
                    format!("{ANONYMOUS}{number}")
                } else if label.starts_with(ANONYMOUS) {
                    format!("{ANONYMOUS}x{label}")
                } else {
                    return Ok(node);
                };
                self.blank(label)
            })?,
            graph,
        ))
    }

    /// `triple` with the blank nodes of its subject and object replaced.
    pub(crate) fn relabelled(
        &self,
        triple: Triple,
        rename: impl Fn(BlankNodeId) -> Result<BlankNodeId>,
    ) -> Result<Triple> {
        let (subject, predicate, object) = triple.into_parts();
        let subject = match subject {
            Subject::BlankNode(node) => Subject::BlankNode(rename(node)?),
            other => other,
        };
        let object = match object {
            Term::BlankNode(node) => Term::BlankNode(rename(node)?),
            other => other,
        };
        Ok(Triple::new(subject, predicate, object))
    }

    /// The blank node `label` of this document.
    pub(crate) fn blank(&self, label: String) -> Result<BlankNodeId> {
        BlankNodeId::try_new(
            Iri::parse_owned(self.base.as_str().to_owned())
                .map_err(|(error, _)| anyhow::anyhow!("{error}"))?,
            label,
        )
        .map_err(|error| anyhow::anyhow!("{error}"))
    }
}
