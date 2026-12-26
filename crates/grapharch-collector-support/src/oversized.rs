//! An RDF or OWL content file above the size a source may have. None of its
//! statements are collected, so nothing is silently cut: the file is
//! reported and the build goes on.
use {
    anyhow::Result,
    grapharch_core::{
        SourceIdentity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        writer::ContributionStream,
    },
    grapharch_rdf_io::MAX_RDF_BYTES,
    oxrdf::NamedNode,
    std::path::Path,
};

/// One source file of more than [`MAX_RDF_BYTES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Oversized {
    bytes: u64,
}

impl Oversized {
    /// Stable diagnostic code of a content file above the size limit.
    pub const CODE: &'static str = "rdf-file-too-large";

    /// A source of `bytes`, when it is above the limit.
    pub fn of(bytes: u64) -> Option<Self> {
        (bytes > MAX_RDF_BYTES).then_some(Self { bytes })
    }

    /// The file at `path`, when it is above the limit.
    pub async fn of_file(path: &Path) -> Result<Option<Self>> {
        Ok(Self::of(async_fs_io::metadata(path).await?.len()))
    }

    fn diagnostic(self, name: &str, source: &str) -> Diagnostic {
        const MIB: u64 = 1024 * 1024;
        Diagnostic::new(
            Severity::Error,
            Self::CODE,
            format!(
                "{name} has {} bytes, more than the {} MiB of one RDF source; \
                 none of its statements are documented",
                self.bytes,
                MAX_RDF_BYTES / MIB
            ),
            source,
        )
        .at(SourceLocation::file(source))
        .suggest(
            "Split the file, or leave it out with ga:excludeSourcePath or \
             ga:excludeSourcePattern",
        )
    }

    /// Report the file, called `name`, as a quality issue of its source.
    pub async fn report(
        self,
        stream: &mut ContributionStream,
        identity: SourceIdentity<'_>,
        name: &str,
    ) -> Result<()> {
        Observer {
            project:   identity.project,
            processor: identity.processor,
            source:    identity.source,
        }
        .contribute(
            stream,
            &NamedNode::new(identity.project)?,
            self.diagnostic(name, identity.source),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_RDF_BYTES, Oversized};

    #[test]
    fn only_a_file_above_the_limit_is_oversized() {
        assert_eq!(Oversized::of(MAX_RDF_BYTES), None);
        let issue = Oversized::of(MAX_RDF_BYTES + 1)
            .unwrap()
            .diagnostic("berths.ttl", "/data/berths.ttl");
        assert_eq!(issue.code, Oversized::CODE);
        assert!(
            issue.message.contains("berths.ttl has 8388609 bytes") &&
                issue.message.contains("8 MiB"),
            "{}",
            issue.message
        );
    }
}
