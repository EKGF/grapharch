//! One run of the preview: build, serve, and build again on every change.
use {
    super::{
        changes::Changes,
        generation::Generation,
        server::{PdfRequest, Server},
        status::{Progress, Status},
    },
    anyhow::{Context, Result},
    grapharch_core::source_walk::SourceFingerprint,
    std::{
        future::Future,
        net::Ipv4Addr,
        path::{Path, PathBuf},
        sync::Arc,
        time::Instant,
    },
    tokio::{
        net::TcpListener,
        sync::{mpsc, watch},
    },
};

/// What a build does with the PDFs of the site.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pdfs {
    /// Compile every PDF.
    #[default]
    Compiled,
    /// Write [`crate::DeferredPdf::BYTES`] in place of each PDF.
    Deferred,
}

/// Builds the website that a preview shows.
pub trait SiteBuilder {
    /// Build the complete site beneath `output` and return its directory.
    /// Builds run one at a time, on the task that runs the preview.
    fn build(
        &self,
        output: &Path,
        pdfs: Pdfs,
    ) -> impl Future<Output = Result<PathBuf>>;
}

/// How a preview is served.
#[derive(Clone, Copy, Debug)]
pub struct PreviewOptions {
    /// The port on this computer; 0 takes any free port.
    pub port:  u16,
    /// Rebuild when a source changes.
    pub watch: bool,
    /// Open the site in the default browser once it is built.
    pub open:  bool,
}

/// A local preview of the website built from one source file or directory.
pub struct Preview<B> {
    builder: B,
    source:  PathBuf,
    options: PreviewOptions,
}

impl<B: SiteBuilder> Preview<B> {
    pub fn new(builder: B, source: PathBuf, options: PreviewOptions) -> Self {
        Self { builder, source, options }
    }

    /// Serve until Ctrl-C. Without watching, a failed build ends the run.
    pub async fn run(self) -> Result<()> {
        let port = self.options.port;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .with_context(|| {
                format!("listen on port {port}; choose another with --port")
            })?;
        let url = format!("http://{}/", listener.local_addr()?);
        let (status, served) = watch::channel(Status::starting());
        // bounded: more PDF requests wait in their connections.
        let (sender, pdfs) = mpsc::channel(8);
        let server = tokio::spawn(Server::new(served, sender).run(listener));
        let builds = Builds {
            preview: &self,
            status,
            current: None,
            compiled: None,
            number: 0,
        };
        // Leaving here drops the generations, which removes their files.
        tokio::select! {
            result = builds.run(&url, pdfs) => result,
            result = server => result?,
            result = tokio::signal::ctrl_c() => {
                result.context("wait for Ctrl-C")
            },
        }
    }
}

/// The builds of one run.
struct Builds<'a, B> {
    preview:  &'a Preview<B>,
    status:   watch::Sender<Status>,
    /// The site being served.
    current:  Option<Arc<Generation>>,
    /// The current site with its PDFs, once one was opened.
    compiled: Option<Arc<Generation>>,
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
        // Watch before the first build, so an edit during it is not missed.
        let mut changes = watch.then(|| Changes::watch(source)).transpose()?;
        let mut seen = SourceFingerprint::read(source).await?;
        println!("Building {}", source.display());
        match self.rebuild().await {
            Err(error) if !watch => return Err(error),
            _ => {},
        }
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
                    let now = SourceFingerprint::read(source).await?;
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
                self.current = Some(site);
                self.compiled = None;
                self.report(Progress::Ready);
                println!(
                    "Built in {:.1} s",
                    started.elapsed().as_secs_f64()
                );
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
        if let Some(site) = &self.compiled {
            return Ok(site.clone());
        }
        println!("Building the PDFs");
        let site = self.generation(Pdfs::Compiled).await?;
        self.compiled = Some(site.clone());
        Ok(site)
    }

    async fn generation(&mut self, pdfs: Pdfs) -> Result<Arc<Generation>> {
        let root = Generation::directory()?;
        let site = self.preview.builder.build(root.path(), pdfs).await?;
        self.number += 1;
        Ok(Arc::new(Generation::new(self.number, root, site)))
    }

    fn report(&self, progress: Progress) {
        self.status
            .send_replace(Status { site: self.current.clone(), progress });
    }
}
