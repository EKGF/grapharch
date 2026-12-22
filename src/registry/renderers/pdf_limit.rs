//! A PDF larger than one publication may hold: the pages beside it are
//! published without it.
use {
    anyhow::Result,
    grapharch_core::diagnostics::{Diagnostic, Severity},
    std::{error::Error, fmt},
};

const MIB: u64 = 1024 * 1024;

/// The limit a PDF exceeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PdfLimit {
    /// The Typst source, which has more than this many bytes, would take too
    /// much memory to compile.
    Source(u64),
    /// The compiled PDF has more than this many bytes.
    Artifact(u64),
}

impl PdfLimit {
    /// The limit that `error` reports, or `error` itself when it is another
    /// failure.
    pub(super) fn caused(error: anyhow::Error) -> Result<Self> {
        match error.downcast_ref::<Self>() {
            Some(limit) => Ok(*limit),
            None => Err(error),
        }
    }

    /// The failure of `target`, which publishes nothing but the PDF `name`.
    pub(super) fn failure(self, target: &str, name: &str) -> anyhow::Error {
        anyhow::anyhow!(
            "{target} publishes only {name}, which cannot be written: {self}; \
             select a smaller scope for the target, or publish the same scope \
             as a website, which is published without a PDF that is too large"
        )
    }

    /// The quality issue of `target`, which is published without its PDF.
    pub(super) fn issue(self, target: &str) -> Diagnostic {
        Diagnostic::new(
            Severity::Error,
            "pdf-too-large",
            format!("{self}; the pages are published without a PDF"),
            target,
        )
        .suggest(
            "Leave large files out with ga:excludeSourcePath or \
             ga:excludeSourcePattern, or publish no PDF with \
             ga:disableRenderer ga:TypstRenderer",
        )
    }
}

impl fmt::Display for PdfLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(bytes) => {
                write!(
                    formatter,
                    "the PDF's Typst source exceeds {} MiB, which takes too \
                     much memory to compile",
                    bytes / MIB
                )
            },
            Self::Artifact(bytes) => {
                write!(formatter, "the PDF exceeds {} MiB", bytes / MIB)
            },
        }
    }
}

impl Error for PdfLimit {}

#[cfg(test)]
#[path = "publication_limit_tests.rs"]
mod tests;
