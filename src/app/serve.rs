//! `grapharch serve`: the build behind a local preview
//! server.
use {
    super::{
        build_output::BuildOutput,
        gallery::GalleryMemory,
        quick_build::{BuildOptions, BuildRequest, BuiltSite},
    },
    anyhow::{Context, Result, bail},
    clap::Args,
    grapharch_collectors_repository::EditionEvidence,
    grapharch_core::{build_policy::BuildPolicy, diagnostics::Diagnostic},
    grapharch_preview::{
        CompleteBuild,
        Pdfs,
        Preview,
        PreviewOptions,
        SiteBuilder,
        Surroundings,
    },
    oxrdf::NamedNode,
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
        sync::Mutex,
    },
};

/// Preview the website that `grapharch build` generates from the same
/// source and options.
#[derive(Args)]
pub struct ServeRequest {
    /// An RDF/Markdown file or directory (defaults to the current directory).
    #[arg(default_value = ".")]
    pub source:   PathBuf,
    /// Parent of the served site, a directory that only previews write to
    /// (default: .grapharch/output in the source directory).
    #[arg(short, long)]
    pub output:   Option<PathBuf>,
    #[command(flatten)]
    pub options:  BuildOptions,
    /// Port on this computer; 0 takes any free port.
    #[arg(short, long, default_value_t = 8770)]
    pub port:     u16,
    /// Open the website in the default browser.
    #[arg(long)]
    pub open:     bool,
    /// Build once and serve that, without rebuilding on changes.
    #[arg(long)]
    pub no_watch: bool,
}

impl ServeRequest {
    /// Serve until Ctrl-C. `policy` decides which issues stop a build, as
    /// for `grapharch build`; a strict failure is reported and the site it
    /// completed is still shown.
    pub async fn serve(&self, policy: BuildPolicy) -> Result<()> {
        let source = async_fs_io::canonicalize(&self.source)
            .await
            .with_context(|| self.source.display().to_string())?;
        let output =
            BuildOutput::of_preview(&source, self.output.as_deref()).await?;
        BuildOutput::announce(&source, output.path()).await?;
        let builder = SourceSite::new(
            source.clone(),
            output.path().to_owned(),
            self.options.clone(),
            policy,
        );
        Preview::new(builder, source, output, PreviewOptions {
            port:  self.port,
            watch: !self.no_watch,
            open:  self.open,
        })
        .run()
        .await
    }
}

/// The website of one source, built as `grapharch build` does.
struct SourceSite {
    source:   PathBuf,
    /// Where complete builds are published.
    output:   PathBuf,
    options:  BuildOptions,
    policy:   BuildPolicy,
    /// The declared targets of the site being served.
    // bounded: the declared targets.
    shown: Mutex<BTreeSet<NamedNode>>,
    /// The issues of the last build, once there is one.
    // bounded: the issue budget of each publication.
    reported: Mutex<Option<Vec<Diagnostic>>>,
}

impl SourceSite {
    /// The site of `source`, which keeps what one build can use of the last.
    fn new(
        source: PathBuf,
        output: PathBuf,
        options: BuildOptions,
        policy: BuildPolicy,
    ) -> Self {
        Self {
            source,
            output,
            options: BuildOptions {
                gallery: GalleryMemory::preview(),
                preview: true,
                ..options
            },
            policy,
            shown: Mutex::default(),
            reported: Mutex::default(),
        }
    }
}

/// The outcome of a build whose issues are not printed yet.
struct Unreported {
    site:  BuiltSite,
    /// The directory it was built in.
    stage: PathBuf,
}

impl SiteBuilder for SourceSite {
    /// The build with PDFs repeats the issues the preview build reported, so
    /// it has no report.
    type Report = Option<Unreported>;

    async fn build(
        &self,
        output: &Path,
        pdfs: Pdfs,
    ) -> Result<CompleteBuild<Self::Report>> {
        let request = BuildRequest {
            source:  self.source.clone(),
            output:  Some(output.to_owned()),
            options: BuildOptions { pdfs, ..self.options.clone() },
        };
        let site = Box::pin(request.publish(self.policy)).await?;
        let mut shown = self.shown.lock().expect("no build panicked");
        // The last good site has what this one would lose.
        if let Some(failure) = site.failure_among(&shown) {
            bail!(failure)
        }
        *shown = site.delivered();
        Ok(CompleteBuild {
            home:   site.home().to_owned(),
            report: (pdfs == Pdfs::Deferred)
                .then(|| Unreported { site, stage: output.to_owned() }),
        })
    }

    fn published(&self, report: Self::Report) {
        let Some(Unreported { site, stage }) = report else {
            return;
        };
        let mut reported = self.reported.lock().expect("no report panicked");
        let outcome = site.report(
            self.options.listing,
            reported.as_deref(),
            |path| {
                path.strip_prefix(&stage).map_or_else(
                    |_| path.to_owned(),
                    |file| self.output.join(file),
                )
            },
        );
        if let Err(error) = outcome {
            eprintln!("error: {error:#}");
        }
        *reported = Some(site.issues());
    }

    async fn surroundings(&self) -> Surroundings {
        let evidence = EditionEvidence::read(&self.source).await;
        Surroundings {
            edition:   evidence.edition(),
            directory: evidence.git_directory(),
        }
    }
}

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
