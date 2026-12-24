//! `grapharch serve` as a user runs it: the site is served, an edit replaces
//! it, a failed build keeps it, and PDFs are compiled when they are opened.
use {
    anyhow::{Context, Result},
    reqwest::{Client, StatusCode},
    std::{path::Path, process::Stdio, time::Duration},
    tokio::{
        io::{AsyncBufReadExt, BufReader, Lines},
        process::{Child, ChildStdout, Command},
        time::{sleep, timeout},
    },
};

/// Longer than any build here takes on a busy machine.
const PATIENCE: Duration = Duration::from_secs(120);

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

#[path = "support/harbour.rs"]
mod harbour;

struct Serving {
    sources: tempfile::TempDir,
    /// The server's temporary directory, which holds only its builds.
    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "only the Ctrl-C test reads it")
    )]
    scratch: tempfile::TempDir,
    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "only the Ctrl-C test reads it")
    )]
    child:   Child,
    _output: Lines<BufReader<ChildStdout>>,
    url:     String,
    client:  Client,
}

impl Serving {
    fn command(sources: &Path, scratch: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
        command
            .args(["serve", "--offline", "--port", "0"])
            .arg(sources)
            .env("TMPDIR", scratch)
            .env("TEMP", scratch)
            .env("TMP", scratch)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        command
    }

    async fn start() -> Result<Self> { Self::start_beside(&[]).await }

    /// Serve the two pages beside `files`.
    async fn start_beside(files: &[(&str, &str)]) -> Result<Self> {
        let sources = tempfile::tempdir()?;
        for (path, body) in files {
            write(sources.path(), path, body);
        }
        write(
            sources.path(),
            "README.md",
            "# Harbour\n\nSee the [guide](guide.md).\n",
        );
        write(
            sources.path(),
            "guide.md",
            "# Guide\n\nFirst edition.\n",
        );
        Self::of(sources).await
    }

    /// Serve what is in `sources`.
    async fn of(sources: tempfile::TempDir) -> Result<Self> {
        let scratch = tempfile::tempdir()?;
        let mut child =
            Self::command(sources.path(), scratch.path()).spawn()?;
        let mut output =
            BufReader::new(child.stdout.take().context("piped")?).lines();
        let url = timeout(PATIENCE, async {
            while let Some(line) = output.next_line().await? {
                if let Some(rest) = line.strip_prefix("Serving ") {
                    return Ok(rest
                        .split_whitespace()
                        .next()
                        .context("a URL")?
                        .to_owned());
                }
            }
            anyhow::bail!("the server stopped before serving")
        })
        .await??;
        Ok(Self {
            sources,
            scratch,
            child,
            _output: output,
            url,
            client: Client::new(),
        })
    }

    async fn page(&self, route: &str) -> Result<String> {
        let response = self
            .client
            .get(format!("{}{route}", self.url))
            .send()
            .await?
            .error_for_status()?;
        Ok(response.text().await?)
    }

    /// The first event an opened page receives in which `expected` occurs.
    async fn event(&self, expected: &str) -> Result<String> {
        timeout(PATIENCE, async {
            let mut response = self
                .client
                .get(format!("{}.grapharch/events", self.url))
                .send()
                .await?
                .error_for_status()?;
            let mut heard = String::new();
            while let Some(chunk) = response.chunk().await? {
                heard.push_str(std::str::from_utf8(&chunk)?);
                if let Some(event) =
                    heard.lines().find(|line| line.contains(expected))
                {
                    return Ok(event.to_owned());
                }
            }
            anyhow::bail!("the events ended: {heard}")
        })
        .await?
        .with_context(|| format!("wait for {expected}"))
    }

    async fn until_page_shows(&self, route: &str, text: &str) -> Result<()> {
        timeout(PATIENCE, async {
            while !self.page(route).await?.contains(text) {
                sleep(Duration::from_millis(100)).await;
            }
            Ok(())
        })
        .await
        .with_context(|| format!("{route} never showed {text:?}"))?
    }
}

#[tokio::test]
async fn an_edit_replaces_the_site_and_a_failed_build_keeps_it() -> Result<()> {
    let serving = Serving::start().await?;
    let sources = serving.sources.path();
    let page = serving.page("guide/").await?;
    assert!(page.contains("First edition."));
    assert!(page.contains("data-grapharch-version"));
    assert!(serving.page("style.css").await?.contains('{'));

    write(
        sources,
        "guide.md",
        "# Guide\n\nSecond edition.\n",
    );
    serving
        .until_page_shows("guide/", "Second edition.")
        .await?;

    // Two MkDocs configurations are ambiguous, which no policy tolerates.
    write(sources, "mkdocs.yml", "site_name: One\n");
    write(sources, "mkdocs.yaml", "site_name: Two\n");
    let failure = serving.event("\"state\":\"failed\"").await?;
    assert!(
        failure.contains("both mkdocs.yml and mkdocs.yaml exist"),
        "{failure}"
    );
    assert!(serving.page("guide/").await?.contains("Second edition."));

    std::fs::remove_file(sources.join("mkdocs.yml"))?;
    std::fs::remove_file(sources.join("mkdocs.yaml"))?;
    write(sources, "guide.md", "# Guide\n\nThird edition.\n");
    serving.until_page_shows("guide/", "Third edition.").await?;
    Ok(())
}

#[tokio::test]
async fn a_failed_first_build_says_so_until_one_succeeds() -> Result<()> {
    let serving = Serving::start_beside(&[
        ("mkdocs.yml", "site_name: One\n"),
        ("mkdocs.yaml", "site_name: Two\n"),
    ])
    .await?;
    let response = serving.client.get(&serving.url).send().await?;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let page = response.text().await?;
    assert!(
        page.contains("<h1>The build failed</h1>"),
        "{page}"
    );
    assert!(
        page.contains("both mkdocs.yml and mkdocs.yaml exist"),
        "{page}"
    );
    assert!(
        page.contains("when a source file changes"),
        "{page}"
    );
    assert!(!page.contains("<h1>Building"), "{page}");
    // An open page takes the same text from its events.
    let event = serving.event("\"state\":\"failed\"").await?;
    assert!(
        event.contains("\"heading\":\"The build failed\""),
        "{event}"
    );

    std::fs::remove_file(serving.sources.path().join("mkdocs.yml"))?;
    std::fs::remove_file(serving.sources.path().join("mkdocs.yaml"))?;
    let ready = serving.event("\"state\":\"ready\"").await?;
    assert!(!ready.contains("waiting"), "{ready}");
    assert!(serving.page("guide/").await?.contains("First edition."));
    Ok(())
}

#[tokio::test]
async fn a_pdf_is_compiled_when_it_is_opened() -> Result<()> {
    let serving = Serving::start().await?;
    let home = serving.page("").await?;
    let link = scraper::Html::parse_document(&home)
        .select(&scraper::Selector::parse("a[href$='.pdf']").unwrap())
        .next()
        .and_then(|link| link.value().attr("href"))
        .context("the home page links its PDF")?
        .to_owned();
    let pdf = serving
        .client
        .get(format!("{}{link}", serving.url))
        .send()
        .await?
        .error_for_status()?;
    assert_eq!(pdf.headers()["content-type"], "application/pdf");
    let pdf = pdf.bytes().await?;
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.len() > 1024, "a real PDF, not its stand-in");
    Ok(())
}

/// Every declared target is previewed at its place in the build's output, and
/// a change that breaks one keeps the last site that had it.
#[tokio::test]
async fn every_declared_target_is_served() -> Result<()> {
    let sources = tempfile::tempdir()?;
    harbour::write(sources.path(), &harbour::separate())?;
    let serving = Serving::of(sources).await?;
    let sources = serving.sources.path();
    let overview = serving.page("").await?;
    assert!(overview.contains("Harbour guide"), "{overview}");
    assert!(
        overview.contains("data-grapharch-version"),
        "{overview}"
    );
    assert!(
        serving
            .page("website/guide/")
            .await?
            .contains("First edition.")
    );
    assert!(
        serving
            .page("specification/")
            .await?
            .contains("Harbour specification")
    );
    let pdf = serving
        .client
        .get(format!("{}pdf/example-spec-pdf.pdf", serving.url))
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.len() > 1024, "a real PDF, not its stand-in");

    write(
        sources,
        "guide.md",
        "# Guide\n\nSecond edition.\n",
    );
    serving
        .until_page_shows("website/guide/", "Second edition.")
        .await?;

    harbour::break_family(sources)?;
    let failure = serving.event("\"state\":\"failed\"").await?;
    assert!(failure.contains("urn:example:"), "{failure}");
    assert!(
        serving
            .page("specification/")
            .await?
            .contains("Harbour specification")
    );
    Ok(())
}

#[tokio::test]
async fn unknown_pages_and_foreign_hosts_are_refused() -> Result<()> {
    let serving = Serving::start().await?;
    let missing = serving
        .client
        .get(format!("{}nothing/here", serving.url))
        .send()
        .await?;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert!(missing.text().await?.contains("Page not found"));
    let foreign = serving
        .client
        .get(&serving.url)
        .header("host", "example.org")
        .send()
        .await?;
    assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn ctrl_c_ends_the_run_and_removes_its_builds() -> Result<()> {
    let mut serving = Serving::start().await?;
    assert!(serving.scratch.path().read_dir()?.next().is_some());
    let process = serving.child.id().context("running")?.to_string();
    let sent = Command::new("kill")
        .args(["-INT", &process])
        .status()
        .await?;
    assert!(sent.success(), "send the interrupt");
    let ended = timeout(PATIENCE, serving.child.wait()).await??;
    assert!(ended.success(), "{ended}");
    assert!(serving.scratch.path().read_dir()?.next().is_none());
    Ok(())
}

#[tokio::test]
async fn without_watching_a_failed_build_ends_the_run() -> Result<()> {
    let sources = tempfile::tempdir()?;
    write(sources.path(), "mkdocs.yml", "site_name: One\n");
    write(sources.path(), "mkdocs.yaml", "site_name: Two\n");
    let scratch = tempfile::tempdir()?;
    let status = timeout(
        PATIENCE,
        Serving::command(sources.path(), scratch.path())
            .arg("--no-watch")
            .status(),
    )
    .await??;
    assert!(!status.success());
    Ok(())
}
