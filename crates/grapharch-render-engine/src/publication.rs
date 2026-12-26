//! A promoted generation and the outcome of one publication request.
use {
    crate::model::PublicationManifest,
    anyhow::{Result, ensure},
    std::path::{Path, PathBuf},
};

/// A successfully promoted artifact generation.
pub struct Publication {
    /// Target-owned artifact directory.
    pub directory: PathBuf,
    /// Provenance identifying the input, plan, and output owner.
    pub manifest:  PublicationManifest,
    /// Directory retaining the generation's Typst source, which is the
    /// artifact directory unless the target owns only its PDF file.
    pub source:    PathBuf,
}

impl Publication {
    /// Own `files` too: outputs that are placed in the directory after its
    /// promotion, such as a website's specifications. The next build then
    /// replaces them with the others. Call it before they are placed, so an
    /// interrupted build leaves nothing that has no owner.
    pub async fn adopt(
        &mut self,
        files: impl IntoIterator<Item = String>,
    ) -> Result<()> {
        for file in files {
            crate::files::validate_artifact_path(&file)?;
            self.manifest.files.push(file);
        }
        self.manifest.files.sort();
        self.manifest.files.dedup();
        ensure!(
            self.manifest.files.len() <= crate::artifact_budget::MAX_ARTIFACTS,
            "website artifact ownership exceeds budget"
        );
        let metadata = grapharch_yaml::to_string(&self.manifest)?;
        ensure!(
            metadata.len() as u64 <= crate::files::METADATA_LIMIT,
            "publication manifest exceeds byte budget"
        );
        async_fs_io::atomic_write_string(
            &self.directory.join("manifest.yaml"),
            &metadata,
        )
        .await?;
        Ok(())
    }

    /// The published PDF edition, if this generation has one.
    pub fn pdf(&self) -> Option<PathBuf> {
        self.manifest
            .pdf
            .as_ref()
            .map(|name| self.directory.join(name))
    }

    /// The Typst source the PDF was compiled from.
    pub fn typst_source(&self) -> PathBuf { self.source.join("main.typ") }

    /// The quality-issues report, when this generation has one.
    pub fn quality_report(&self) -> Option<PathBuf> {
        let report = self.directory.join(QUALITY_REPORT);
        report.is_file().then_some(report)
    }

    /// Report every issue, print the one-line summary with the report path,
    /// and fail when the build policy says the issues fail the build. Call it
    /// after all output is written.
    pub fn conclude(&self) -> Result<()> {
        self.conclude_with(&[], Path::to_owned)
    }

    /// [`Self::conclude`], counting the issues of publications built beside
    /// this one, such as a website's specifications. `place` tells where a
    /// file will be that is still in the directory of the build.
    pub fn conclude_with(
        &self,
        beside: &[grapharch_core::diagnostics::Diagnostic],
        place: impl Fn(&Path) -> PathBuf,
    ) -> Result<()> {
        for issue in beside {
            eprintln!("{issue}");
        }
        let verdict = self
            .manifest
            .policy
            .verdict(self.manifest.diagnostics.iter().chain(beside));
        for issue in &self.manifest.diagnostics {
            eprintln!("{issue}");
        }
        eprintln!(
            "{}",
            verdict.summary(
                self.quality_report().map(|path| place(&path)).as_deref()
            )
        );
        verdict.ensure_passed()
    }
}

/// Route of a website's quality-issues report.
pub const QUALITY_REPORT: &str = "quality-issues.html";

/// Superseded work never replaces a newer accepted request's artifacts.
pub enum PublishOutcome {
    /// A complete generation was promoted.
    Published(Box<Publication>),
    /// A newer request superseded this work.
    Superseded,
}
