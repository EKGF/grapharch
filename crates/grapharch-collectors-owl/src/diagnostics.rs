//! The quality issues an OWL source reports.
use {
    anyhow::Result,
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        writer::ContributionStream,
    },
    grapharch_rdf_io::owl::{ImportEntry, ImportLocation, Unmapped},
    oxrdf::NamedNode,
};

/// Stable diagnostic code of a content OWL file that could not be read.
pub(crate) const INVALID_OWL: &str = "invalid-owl-file-skipped";

/// Stable diagnostic code of an OWL construct the RDF mapping left out.
pub(crate) const OWL_NOT_MAPPED: &str = "owl-construct-not-mapped";

/// Stable diagnostic code of the import locations RDF cannot state.
pub(crate) const LOCATIONS_DROPPED: &str = "owl-import-locations-dropped";

/// How many unmapped constructs one source reports one by one; the rest are
/// counted in a final issue.
const MAX_REPORTED: u64 = 256;

/// An OWL construct left out of the knowledge graph.
pub(crate) enum NotMapped {
    /// The OWL 2 mapping to RDF has no statements for it.
    Owl(Unmapped),
    /// Its statements use a term the knowledge graph cannot hold.
    Unrepresentable(String),
}

/// Reports the quality issues of one OWL source.
pub(crate) struct OwlIssues<'a> {
    input:    &'a FileInput,
    unmapped: u64,
}

impl<'a> OwlIssues<'a> {
    pub(crate) fn new(input: &'a FileInput) -> Self {
        Self { input, unmapped: 0 }
    }

    async fn report(
        &self,
        stream: &mut ContributionStream,
        diagnostic: Diagnostic,
    ) -> Result<()> {
        let source = self.input.source();
        Observer {
            project: self.input.project.as_str(),
            processor: self.input.collector.as_str(),
            source,
        }
        .contribute(
            stream,
            &NamedNode::new(self.input.project.as_str())?,
            diagnostic.at(SourceLocation::file(source)),
        )
        .await
    }

    /// The document could not be read; it is skipped.
    pub(crate) async fn invalid(
        &self,
        stream: &mut ContributionStream,
        error: &str,
    ) -> Result<()> {
        let source = self.input.source();
        self.report(
            stream,
            Diagnostic::new(
                Severity::Error,
                INVALID_OWL,
                format!("{error}; the file is skipped"),
                source,
            )
            .suggest("Fix the reported OWL syntax error"),
        )
        .await
    }

    /// The locations an OWL/JSON import states, which neither RDF nor any
    /// other OWL syntax can hold: only the import IRI is kept.
    pub(crate) async fn import(
        &self,
        stream: &mut ContributionStream,
        import: &ImportEntry,
    ) -> Result<()> {
        if import.locations().is_empty() {
            return Ok(())
        }
        // bounded: the locations of one import entry.
        let locations = import
            .locations()
            .iter()
            .map(ImportLocation::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        self.report(
            stream,
            Diagnostic::new(
                Severity::Info,
                LOCATIONS_DROPPED,
                format!(
                    "the import of {} keeps its IRI, but its locations are \
                     not stated in the knowledge graph: {locations}",
                    import.iri()
                ),
                self.input.source(),
            ),
        )
        .await
    }

    /// One construct the RDF mapping left out.
    pub(crate) async fn unmapped(
        &mut self,
        stream: &mut ContributionStream,
        unmapped: NotMapped,
    ) -> Result<()> {
        self.unmapped += 1;
        if self.unmapped > MAX_REPORTED {
            return Ok(())
        }
        let source = self.input.source().to_owned();
        let message = match unmapped {
            NotMapped::Owl(Unmapped::Axiom { kind, reason }) => {
                format!(
                    "a {kind} axiom is not mapped to RDF and is left out of \
                     the knowledge graph: {reason}"
                )
            },
            NotMapped::Unrepresentable(reason) => {
                format!(
                    "an OWL construct is left out of the knowledge graph: \
                     {reason}"
                )
            },
            NotMapped::Owl(Unmapped::Header { reason }) => {
                format!(
                    "an import or ontology annotation is not mapped to RDF \
                     and is left out of the knowledge graph: {reason}"
                )
            },
        };
        self.report(
            stream,
            Diagnostic::new(
                Severity::Warning,
                OWL_NOT_MAPPED,
                message,
                &source,
            )
            .suggest(
                "Publish the ontology in an RDF syntax as well, or express \
                 the construct with supported OWL 2 axioms",
            ),
        )
        .await
    }

    /// Count the constructs beyond the individually reported ones.
    pub(crate) async fn finish(
        self,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        if self.unmapped <= MAX_REPORTED {
            return Ok(())
        }
        let source = self.input.source().to_owned();
        self.report(
            stream,
            Diagnostic::new(
                Severity::Warning,
                OWL_NOT_MAPPED,
                format!(
                    "{} further OWL constructs are not mapped to RDF and are \
                     left out of the knowledge graph",
                    self.unmapped - MAX_REPORTED
                ),
                &source,
            ),
        )
        .await
    }
}
