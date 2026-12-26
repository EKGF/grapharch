//! `grapharch serve`: the build behind a local preview
//! server.
use {
    super::{
        build_output::BuildOutput,
        gallery::GalleryMemory,
        quick_build::{BuildOptions, BuildRequest},
    },
    anyhow::{Context, Result, bail},
    clap::Args,
    grapharch_core::build_policy::BuildPolicy,
    grapharch_preview::{Pdfs, Preview, PreviewOptions, SiteBuilder},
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
    source:  PathBuf,
    /// Where complete builds are published.
    output:  PathBuf,
    options: BuildOptions,
    policy:  BuildPolicy,
    /// The declared targets of the site being served.
    // bounded: the declared targets.
    shown: Mutex<BTreeSet<NamedNode>>,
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
        }
    }
}

impl SiteBuilder for SourceSite {
    async fn build(&self, output: &Path, pdfs: Pdfs) -> Result<PathBuf> {
        let request = BuildRequest {
            source:  self.source.clone(),
            output:  Some(output.to_owned()),
            options: BuildOptions { pdfs, ..self.options.clone() },
        };
        let site = Box::pin(request.publish(self.policy)).await?;
        // The build with PDFs repeats the issues the preview build reported.
        if pdfs == Pdfs::Deferred &&
            let Err(error) = site.conclude_as(|path| {
                // The build moves to the output when it is complete.
                path.strip_prefix(output).map_or_else(
                    |_| path.to_owned(),
                    |file| self.output.join(file),
                )
            })
        {
            eprintln!("error: {error:#}");
        }
        let mut shown = self.shown.lock().expect("no build panicked");
        // The last good site has what this one would lose.
        if let Some(failure) = site.failure_among(&shown) {
            bail!(failure)
        }
        *shown = site.delivered();
        Ok(site.home().to_owned())
    }
}

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
