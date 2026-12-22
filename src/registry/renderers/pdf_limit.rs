//! A PDF larger than one publication may hold: the pages beside it are
//! published without it.
use {
    anyhow::Result,
    grapharch_core::{
        diagnostics::{Diagnostic, Severity},
        family_limits::TYPST_SOURCE_BYTES,
    },
    std::{error::Error, fmt},
};

const MIB: u64 = 1024 * 1024;

/// The limit a PDF exceeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PdfLimit {
    /// The Typst source is too large to compile.
    Source,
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
            Self::Source => {
                write!(
                    formatter,
                    "the PDF's Typst source exceeds {} MiB",
                    TYPST_SOURCE_BYTES / MIB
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
mod tests {
    use {
        crate::{
            app::quick_build::{BuildOptions, BuildRequest},
            registry::renderers::{PublishOutcome, Publisher},
        },
        anyhow::{Result, bail},
        grapharch_core::{build_policy::BuildPolicy, pdf_name::Edition},
    };

    /// Build a one-page website whose PDF may have `bytes` bytes.
    async fn website(
        root: &std::path::Path,
        bytes: u64,
        policy: BuildPolicy,
    ) -> Result<PublishOutcome> {
        let source = root.join("source");
        async_fs_io::ensure_dir(&source).await?;
        async_fs_io::write_bytes(
            source.join("index.md"),
            b"# Home\n\nThe berths follow.\n",
        )
        .await?;
        let request = BuildRequest {
            source,
            output: root.join("output"),
            options: BuildOptions::offline(),
        };
        let (dataset, plan) = Box::pin(request.collect()).await?;
        let mut publisher = Publisher::new(dataset)
            .with_edition(Edition::Default)
            .with_policy(policy);
        publisher.pdf_bytes = bytes;
        publisher.render(&plan, &request.output).await
    }

    #[tokio::test]
    async fn a_site_is_published_without_a_pdf_that_is_too_large() -> Result<()>
    {
        for (bytes, attached) in [(128 * 1024 * 1024, true), (1024, false)] {
            let root = tempfile::tempdir()?;
            let PublishOutcome::Published(publication) =
                website(root.path(), bytes, BuildPolicy::Lenient).await?
            else {
                bail!("the website must be published")
            };
            let codes: Vec<_> = publication
                .manifest
                .diagnostics
                .iter()
                .map(|issue| issue.code.as_str())
                .collect(); // bounded: the issues of one page.
            assert_eq!(!codes.contains(&"pdf-too-large"), attached);
            assert_eq!(publication.manifest.pdf.is_some(), attached);
            let home = String::from_utf8(
                async_fs_io::read_bounded(
                    publication.directory.join("index.html"),
                    1024 * 1024,
                )
                .await?,
            )?;
            assert!(home.contains("The berths follow."));
            assert_eq!(home.contains(".pdf\""), attached);
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_fail_fast_build_stops_at_a_pdf_that_is_too_large() -> Result<()>
    {
        let root = tempfile::tempdir()?;
        let error = website(root.path(), 1024, BuildPolicy::FailFast)
            .await
            .err()
            .expect("fail-fast stops");
        assert!(format!("{error:#}").contains("pdf-too-large"));
        Ok(())
    }
}
