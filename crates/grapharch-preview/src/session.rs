//! One run of the preview: build, serve, and build again on every change.
use {
    super::{
        changes::Changes,
        generation::Generation,
        output::OutputDirectory,
        server::{PdfRequest, Server},
        shown_path::ShownPath,
        status::{Progress, Status},
    },
    anyhow::{Context, Result},
    grapharch_core::{pdf_name::Edition, source_walk::SourceFingerprint},
    std::{
        future::Future,
        net::Ipv4Addr,
        path::{Path, PathBuf},
        sync::Arc,
        time::{Duration, Instant},
    },
    tokio::{
        net::TcpListener,
        sync::{mpsc, watch},
    },
};

/// How long the open pages have to hear that the builds ended.
const FAREWELL: Duration = Duration::from_secs(1);

/// What a build does with the PDFs of the site.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pdfs {
    /// Compile every PDF.
    #[default]
    Compiled,
    /// Write [`crate::DeferredPdf::BYTES`] in place of each PDF.
    Deferred,
}

/// A complete build that is not published yet.
pub struct CompleteBuild<R> {
    /// The canonical path of the directory of its home page.
    pub home:   PathBuf,
    /// What to say about it once it is published.
    pub report: R,
}

/// What a build learns about its sources besides their files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surroundings {
    /// The edition that a build makes; it changes with the branch.
    pub edition:   Edition,
    /// The directory that changes when the edition may have.
    pub directory: Option<PathBuf>,
}

/// Everything that asks for another build when it changes.
#[derive(PartialEq, Eq)]
struct Seen {
    files:        SourceFingerprint,
    surroundings: Surroundings,
}

/// Builds the website that a preview shows.
pub trait SiteBuilder {
    /// What the builder reports about a build.
    type Report;

    /// Build the complete site beneath `output`, a new directory. Builds run
    /// one at a time, on the task that runs the preview.
    fn build(
        &self,
        output: &Path,
        pdfs: Pdfs,
    ) -> impl Future<Output = Result<CompleteBuild<Self::Report>>>;

    /// The files of the build that gave `report` are in the output directory
    /// now.
    fn published(&self, report: Self::Report);

    /// What the next build learns besides the files of the source.
    fn surroundings(&self) -> impl Future<Output = Surroundings>;
}

/// How a preview is served.
#[derive(Clone, Copy, Debug)]
pub struct PreviewOptions {
    /// The port on this computer; 0 takes any free port.
    pub port:  u16,
    /// Rebuild when a source changes.
    pub watch: bool,
    /// Open the site in the default browser.
    pub open:  bool,
}

/// A local preview of the website built from one source file or directory.
pub struct Preview<B> {
    builder: B,
    source:  PathBuf,
    output:  OutputDirectory,
    options: PreviewOptions,
}

impl<B: SiteBuilder> Preview<B> {
    /// A preview of `source` that publishes its builds in `output`.
    pub fn new(
        builder: B,
        source: PathBuf,
        output: OutputDirectory,
        options: PreviewOptions,
    ) -> Self {
        Self { builder, source, output, options }
    }

    /// Serve until Ctrl-C, at first the site that an earlier run left. The
    /// last complete site stays in the output directory. Without watching, a
    /// failed build ends the run.
    pub async fn run(self) -> Result<()> {
        let port = self.options.port;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .with_context(|| {
                format!("listen on port {port}; choose another with --port")
            })?;
        let url = format!("http://{}/", listener.local_addr()?);
        self.output.announce(&url).await?;
        let last = self.output.last_home().await?.map(|home| {
            Arc::new(Generation::new(0, home, self.output.access()))
        });
        let (status, served) =
            watch::channel(Status::starting(last.clone(), self.options.watch));
        // bounded: more PDF requests wait in their connections.
        let (sender, pdfs) = mpsc::channel(8);
        let mut server =
            tokio::spawn(Server::new(served, sender).run(listener));
        let builds = Builds {
            preview: &self,
            status,
            current: last,
            compiled: false,
            number: 0,
        };
        let result = tokio::select! {
            result = builds.run(&url, pdfs) => {
                // The builds have ended, which ends the server once the open
                // pages have heard why. A page that keeps its connection
                // does not hold it.
                let _ = tokio::time::timeout(FAREWELL, &mut server).await;
                server.abort();
                result
            },
            result = &mut server => result?,
            result = tokio::signal::ctrl_c() => {
                result.context("wait for Ctrl-C")
            },
        };
        self.output.discard_builds().await?;
        result
    }
}

/// The builds of one run.
struct Builds<'a, B> {
    preview:  &'a Preview<B>,
    status:   watch::Sender<Status>,
    /// The site being served.
    current:  Option<Arc<Generation>>,
    /// The PDFs of the current site are compiled, because one was opened.
    compiled: bool,
    number:   u64,
}

impl<B: SiteBuilder> Builds<'_, B> {
    async fn run(
        mut self,
        url: &str,
        mut pdfs: mpsc::Receiver<PdfRequest>,
    ) -> Result<()> {
        let PreviewOptions { watch, open, .. } = self.preview.options;
        let source = &self.preview.source;
        let output = self.preview.output.path();
        // Watch before the first build, so an edit during it is not missed.
        let surroundings = self.preview.builder.surroundings().await;
        let mut changes = watch
            .then(|| {
                Changes::watch(
                    source,
                    output,
                    surroundings.directory.as_deref(),
                )
            })
            .transpose()?;
        let mut seen = Seen {
            files: SourceFingerprint::read(source).await?,
            surroundings,
        };
        println!(
            "Serving {url}{} Press Ctrl-C to stop.",
            if watch {
                " and rebuilding on every change."
            } else {
                "."
            }
        );
        if open && let Err(error) = open::that_detached(url) {
            tracing::warn!("open the browser: {error}");
        }
        match self.rebuild().await {
            Err(error) if !watch => return Err(error),
            _ => {},
        }
        loop {
            let changed = async {
                match &mut changes {
                    Some(changes) => changes.settled().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                result = changed => {
                    result?;
                    let now = Seen {
                        files: SourceFingerprint::read(source).await?,
                        surroundings:
                            self.preview.builder.surroundings().await,
                    };
                    if now != seen {
                        seen = now;
                        // The failure is shown; the next change tries again.
                        let _ = self.rebuild().await;
                    }
                },
                Some(reply) = pdfs.recv() => {
                    let site = self.with_pdfs().await;
                    // The browser may have stopped waiting.
                    let _ = reply.send(site.map_err(|error| format!("{error:#}")));
                },
            }
        }
    }

    /// Build the site without its PDFs and serve it if that succeeds.
    async fn rebuild(&mut self) -> Result<()> {
        self.report(Progress::Building);
        let started = Instant::now();
        match self.generation(Pdfs::Deferred).await {
            Ok(site) => {
                println!(
                    "Built in {:.1} s: {}",
                    started.elapsed().as_secs_f64(),
                    ShownPath::of(&site.site().join("index.html")).await
                );
                self.current = Some(site);
                self.compiled = false;
                self.report(Progress::Ready);
                Ok(())
            },
            Err(error) => {
                let message = format!("{error:#}");
                eprintln!("error: {message}");
                self.report(Progress::Failed(message.into()));
                Err(error)
            },
        }
    }

    /// The current site with its PDFs, built at most once.
    async fn with_pdfs(&mut self) -> Result<Arc<Generation>> {
        if let Some(site) = &self.current &&
            self.compiled
        {
            return Ok(site.clone());
        }
        println!("Building the PDFs");
        let site = self.generation(Pdfs::Compiled).await?;
        self.compiled = true;
        self.current = Some(site.clone());
        self.status
            .send_modify(|status| status.site = self.current.clone());
        Ok(site)
    }

    async fn generation(&mut self, pdfs: Pdfs) -> Result<Arc<Generation>> {
        let output = &self.preview.output;
        let stage = output.stage().await?;
        let builder = &self.preview.builder;
        let build = match builder.build(stage.path(), pdfs).await {
            Ok(build) => build,
            Err(error) => {
                stage.discard().await;
                return Err(error);
            },
        };
        let site = output.publish(stage, &build.home).await?;
        builder.published(build.report);
        // The pages of a build with its PDFs are those already shown, so the
        // open ones need no reload.
        if pdfs == Pdfs::Deferred {
            self.number += 1;
        }
        Ok(Arc::new(Generation::new(
            self.number,
            site,
            output.access(),
        )))
    }

    fn report(&self, progress: Progress) {
        self.status.send_replace(Status {
            site: self.current.clone(),
            progress,
            watching: self.preview.options.watch,
        });
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::output::Chosen,
        tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpStream,
            sync::Notify,
        },
    };

    /// A build that fails once the test has a page open.
    struct FailsWhenSeen(Arc<Notify>);

    impl SiteBuilder for FailsWhenSeen {
        type Report = ();

        async fn build(&self, _: &Path, _: Pdfs) -> Result<CompleteBuild<()>> {
            self.0.notified().await;
            anyhow::bail!("no berth is free")
        }

        fn published(&self, _: ()) {}

        async fn surroundings(&self) -> Surroundings {
            Surroundings { edition: Edition::Default, directory: None }
        }
    }

    #[tokio::test]
    async fn an_open_page_hears_why_a_build_without_watching_failed()
    -> Result<()> {
        let sources = tempfile::tempdir()?;
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await?
            .local_addr()?
            .port();
        let seen = Arc::new(Notify::new());
        let preview = Preview::new(
            FailsWhenSeen(seen.clone()),
            sources.path().to_owned(),
            OutputDirectory::acquire(
                &sources.path().join("output"),
                Chosen::ByDefault,
            )
            .await?,
            PreviewOptions { port, watch: false, open: false },
        );
        let page = async {
            let mut page = loop {
                match TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await {
                    Ok(page) => break page,
                    Err(_) => tokio::time::sleep(FAREWELL / 50).await,
                }
            };
            page.write_all(
                b"GET /.grapharch/events HTTP/1.1\r\nHost: localhost\r\n\r\n",
            )
            .await?;
            let mut heard = Vec::new();
            while !String::from_utf8_lossy(&heard).contains("building") {
                anyhow::ensure!(page.read_buf(&mut heard).await? > 0);
            }
            seen.notify_one();
            // The stream ends with the server.
            page.read_to_end(&mut heard).await?;
            Ok(String::from_utf8(heard)?)
        };
        let (result, heard) =
            tokio::time::timeout(Duration::from_secs(60), async {
                tokio::join!(preview.run(), page)
            })
            .await?;
        assert!(result.is_err());
        let heard = heard?;
        assert!(heard.contains("no berth is free"), "{heard}");
        assert!(
            heard.contains("grapharch serve has stopped"),
            "{heard}"
        );
        Ok(())
    }
}
