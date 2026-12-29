//! The quality issues an OWL source reports.
use {
    anyhow::Result,
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        writer::ContributionStream,
    },
    grapharch_rdf_io::owl::{
        Deviation,
        GrammarDeviation,
        ImportEntry,
        ImportLocation,
        Unmapped,
    },
    oxrdf::NamedNode,
};

/// Stable diagnostic code of a content OWL file that could not be read.
pub(crate) const INVALID_OWL: &str = "invalid-owl-file-skipped";

/// Stable diagnostic code of an OWL construct the RDF mapping left out.
pub(crate) const OWL_NOT_MAPPED: &str = "owl-construct-not-mapped";

/// Stable diagnostic code of the import locations RDF cannot state.
pub(crate) const LOCATIONS_DROPPED: &str = "owl-import-locations-dropped";

/// Stable diagnostic code of a form that is not in the grammar of the syntax.
pub(crate) const OUTSIDE_GRAMMAR: &str = "owl-form-outside-grammar";

/// How many unmapped constructs, and how many forms outside the grammar, one
/// source reports one by one; the rest are counted in a final issue.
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
    input:      &'a FileInput,
    unmapped:   u64,
    deviations: u64,
}

impl<'a> OwlIssues<'a> {
    pub(crate) fn new(input: &'a FileInput) -> Self {
        Self { input, unmapped: 0, deviations: 0 }
    }

    async fn report(
        &self,
        stream: &mut ContributionStream,
        diagnostic: Diagnostic,
    ) -> Result<()> {
        let file = SourceLocation::file(self.input.source());
        self.report_at(stream, diagnostic, file).await
    }

    async fn report_at(
        &self,
        stream: &mut ContributionStream,
        diagnostic: Diagnostic,
        location: SourceLocation,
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
            diagnostic.at(location),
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

    /// One place that is read, but whose form other tools can refuse.
    pub(crate) async fn deviation(
        &mut self,
        stream: &mut ContributionStream,
        deviation: &Deviation,
    ) -> Result<()> {
        self.deviations += 1;
        if self.deviations > MAX_REPORTED {
            return Ok(())
        }
        let source = self.input.source();
        let subject = deviation.subject.as_ref().map_or_else(
            || "an anonymous entity".to_owned(),
            |entity| entity.iri().to_string(),
        );
        let form = match deviation.construct {
            GrammarDeviation::KeyCommas => {
                format!("HasKey: of {subject} has commas between properties")
            },
            GrammarDeviation::ClassExpressionFrame => {
                "Class: is followed by a class expression instead of a name"
                    .to_owned()
            },
            GrammarDeviation::InversePropertyFrame => {
                "ObjectProperty: is followed by an inverse property instead of \
                 a name"
                    .to_owned()
            },
            GrammarDeviation::AnnotationsBeforeName => {
                format!("the annotations of {subject} are before its name")
            },
        };
        let location = u32::try_from(deviation.position.line().get())
            .map_or_else(
                |_| SourceLocation::file(source),
                |line| SourceLocation::line(source, line),
            );
        self.report_at(
            stream,
            Diagnostic::new(
                Severity::Info,
                OUTSIDE_GRAMMAR,
                format!(
                    "{form}. GraphArch reads this form, which Protégé and \
                     ROBOT write, but it is not in the W3C grammar of \
                     Manchester Syntax"
                ),
                source,
            )
            .suggest(
                "Offer the ontology in another syntax as well, such as \
                 Turtle, for tools that cannot read this file",
            ),
            location,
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

    /// Count what is beyond the individually reported issues.
    pub(crate) async fn finish(
        self,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        if self.deviations > MAX_REPORTED {
            self.report(
                stream,
                Diagnostic::new(
                    Severity::Info,
                    OUTSIDE_GRAMMAR,
                    format!(
                        "{} further forms are not in the W3C grammar of \
                         Manchester Syntax",
                        self.deviations - MAX_REPORTED
                    ),
                    self.input.source(),
                ),
            )
            .await?;
        }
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
