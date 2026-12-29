//! New blank node labels for the statements that come from an OWL original.
use {
    super::source::OntologySource,
    anyhow::Result,
    iri_rfc3987::Iri,
    rdf_structural_model::{BlankNodeId, Subject, Term, Triple},
};

impl OntologySource<'_> {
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
