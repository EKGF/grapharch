//! A remote RDF document its host could not deliver: a source problem
//! reported as a quality issue, not a failed build.
use {
    anyhow::Result,
    grapharch_core::{
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity},
        network::NetworkError,
        writer::ContributionStream,
    },
    oxrdf::NamedNode,
    std::{fmt, time::Duration},
};

/// The longest a remote RDF fetch may take, connection to last byte, so a
/// hanging host cannot stall a build.
pub const REMOTE_RDF_FETCH_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest establishing a connection to a remote RDF host may take.
pub const REMOTE_RDF_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Stable diagnostic code of a remote RDF document whose host could not
/// deliver it.
pub const REMOTE_RDF_UNAVAILABLE: &str = "remote-rdf-unavailable";

/// The host of a remote RDF document did not deliver it, or an offline build
/// did not ask and has no copy: unreachable, timed out, answered with an error
/// status or broke off the transfer. Content the host did deliver but that is
/// wrong (type, size, syntax) is not this.
#[derive(Debug)]
pub struct Unavailable(pub NetworkError);

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            NetworkError::Offline(_) => "no earlier build kept the document",
            _ => "the RDF URL host did not deliver the document",
        })
    }
}

impl std::error::Error for Unavailable {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

impl Unavailable {
    /// Whether `error` is a delivery failure rather than a content or
    /// configuration defect.
    pub fn is(error: &anyhow::Error) -> bool {
        error.downcast_ref::<Self>().is_some()
    }

    /// Record `error` against `url` as an error-severity quality issue: the
    /// build continues without the document's statements.
    pub async fn report(
        observer: &Observer<'_>,
        url: &url::Url,
        error: &anyhow::Error,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        observer
            .contribute(
                stream,
                &NamedNode::new(url.as_str())?,
                Diagnostic::new(
                    Severity::Error,
                    REMOTE_RDF_UNAVAILABLE,
                    format!(
                        "remote RDF document {url} could not be fetched \
                         ({error:#}); the build continues without its \
                         statements"
                    ),
                    url.as_str(),
                )
                .suggest(
                    if NetworkError::is_offline(error) {
                        "Build once without --offline to keep the document"
                    } else {
                        "Check that the host is reachable and serves the \
                         document, then build again"
                    },
                ),
            )
            .await
    }
}
