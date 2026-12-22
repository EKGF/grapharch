//! `grapharch serve`: the zero-configuration build behind a local preview
//! server.
use {
    super::quick_build::{BuildOptions, BuildRequest},
    anyhow::{Context, Result},
    clap::Args,
    grapharch_core::build_policy::BuildPolicy,
    grapharch_preview::{Pdfs, Preview, PreviewOptions, SiteBuilder},
    std::path::{Path, PathBuf},
};

/// Preview the website that `grapharch build` generates from the same
/// source and options.
#[derive(Args)]
pub struct ServeRequest {
    /// An RDF/Markdown file or directory (defaults to the current directory).
    #[arg(default_value = ".")]
    pub source:   PathBuf,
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
        let builder = SourceSite {
            source: source.clone(),
            options: self.options.clone(),
            policy,
        };
        Preview::new(builder, source, PreviewOptions {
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
    options: BuildOptions,
    policy:  BuildPolicy,
}

impl SiteBuilder for SourceSite {
    async fn build(&self, output: &Path, pdfs: Pdfs) -> Result<PathBuf> {
        let request = BuildRequest {
            source:  self.source.clone(),
            output:  output.to_owned(),
            options: BuildOptions { pdfs, ..self.options.clone() },
        };
        let site = Box::pin(request.publish(self.policy)).await?;
        // The build with PDFs repeats the issues the preview build reported.
        if pdfs == Pdfs::Deferred &&
            let Err(error) = site.conclude()
        {
            eprintln!("error: {error:#}");
        }
        Ok(site.directory().to_owned())
    }
}
