//! Recording of one book worker outcome against its book.
use {
    super::{Book, file_hash},
    crate::publication::core::diagnostics::{Diagnostic, Severity},
    anyhow::{Result, ensure},
    std::path::Path,
};

impl Book {
    /// Record one worker outcome for this book. The build policy decides
    /// whether a failed compilation stops the build or becomes an issue.
    pub(super) async fn record_compilation(
        &mut self,
        stage: &Path,
        result: Result<()>,
        policy: crate::publication::core::build_policy::BuildPolicy,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Result<()> {
        let error = match result {
            Ok(()) => {
                let pdf = self.source.replace(".typ", ".pdf");
                self.pdf_digest = Some(
                    file_hash(
                        &stage.join(&pdf),
                        crate::publication::core::family_limits::ARTIFACT_BYTES,
                    )
                    .await?,
                );
                self.pdf = Some(pdf);
                self.status = "ready".into();
                tracing::info!(book=%self.title,subject=%self.id,"book PDF completed");
                return Ok(());
            },
            Err(error) => error,
        };
        let issue = policy.admit(
            Diagnostic::new(
                Severity::Error,
                "book-render-failed",
                format!(
                    "PDF generation failed for book {} ({}): {error:#}; the \
                     book is published without its PDF",
                    self.title, self.id
                ),
                self.id.clone(),
            )
            .suggest("Fix the content the PDF compiler reports"),
        )?;
        ensure!(
            diagnostics.len() < 1024,
            "book diagnostic budget exceeded"
        );
        let partial = stage.join(&self.source).with_extension("pdf");
        match async_fs_io::symlink_metadata(&partial).await {
            Ok(meta) => {
                ensure!(
                    meta.is_file() && !meta.file_type().is_symlink(),
                    "worker left an invalid partial PDF"
                );
                async_fs_io::remove_file(partial).await?;
            },
            Err(e) if e.kind() == Some(std::io::ErrorKind::NotFound) => {},
            Err(e) => return Err(e.into()),
        }
        self.status = "failed".into();
        diagnostics.push(issue);
        Ok(())
    }
}
