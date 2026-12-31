//! A discovered ontology or RDF document, collected by the suite that reads
//! its syntax: the OWL Collector Suite for an OWL 2 structural syntax, the
//! RDF Collector Suite for every RDF serialization.
use {
    anyhow::Result,
    async_trait::async_trait,
    grapharch_collector_support::source_part::SourcePart,
    grapharch_collectors_owl::OwlFile,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        SourceIdentity,
        source_file::SourceFile,
        writer::ContributionStream,
    },
};

/// One discovered graph source.
pub(crate) enum GraphSource {
    Rdf(RdfFile),
    Owl(OwlFile),
}

impl GraphSource {
    /// The collector of the document at `path`, chosen by its extension
    /// confirmed by its first bytes.
    pub(crate) async fn new(
        project: &str,
        collector: &str,
        file: SourceFile,
    ) -> Result<Self> {
        Ok(if OwlFile::reads(file.path()).await? {
            Self::Owl(OwlFile::new(project, collector, file)?)
        } else {
            Self::Rdf(RdfFile::new(project, collector, file)?)
        })
    }

    /// Also retain the document's exact text, which the website publishes
    /// beside the serializations of an ontology.
    pub(crate) fn retaining_text(self) -> Self {
        match self {
            Self::Rdf(file) => Self::Rdf(file.retaining_text(true)),
            Self::Owl(file) => Self::Owl(file.retaining_text(true)),
        }
    }

    /// Collect only `part` of the document. An OWL document is all content.
    pub(crate) fn with_part(self, part: Option<SourcePart>) -> Self {
        match self {
            Self::Rdf(file) => Self::Rdf(file.with_part(part)),
            Self::Owl(file) => Self::Owl(file),
        }
    }

    /// A content document: one that cannot be read is skipped with a
    /// quality issue.
    pub(crate) fn content(self) -> Self {
        match self {
            Self::Rdf(file) => Self::Rdf(file.as_content()),
            Self::Owl(file) => Self::Owl(file.as_content()),
        }
    }
}

#[async_trait]
impl Collector for GraphSource {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        match self {
            Self::Rdf(file) => file.identity(),
            Self::Owl(file) => file.identity(),
        }
    }

    fn role(&self) -> grapharch_core::SourceRole {
        match self {
            Self::Rdf(file) => file.role(),
            Self::Owl(file) => file.role(),
        }
    }

    fn states_rdf(&self) -> bool {
        match self {
            Self::Rdf(file) => file.states_rdf(),
            Self::Owl(file) => file.states_rdf(),
        }
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        match self {
            Self::Rdf(file) => file.produce(output).await,
            Self::Owl(file) => file.produce(output).await,
        }
    }
}
