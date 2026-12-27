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
#[path = "support/site_fixture.rs"]
mod site_fixture;

struct Serving {
    sources: tempfile::TempDir,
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
    fn command(sources: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
        command
            .args(["serve", "--offline", "--port", "0"])
            .arg(sources)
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

    /// Serve what is in `sources`, and wait for the end of the first build.
    async fn of(sources: tempfile::TempDir) -> Result<Self> {
        let serving = Self::building(sources).await?;
        serving.event_without("\"state\":\"building\"").await?;
        Ok(serving)
    }

    /// Serve what is in `sources`, whose first build may still run.
    async fn building(sources: tempfile::TempDir) -> Result<Self> {
        let mut child = Self::command(sources.path()).spawn()?;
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
        self.event_where(|line| line.contains(expected))
            .await
            .with_context(|| format!("wait for {expected}"))
    }

    /// The first event an opened page receives without `other` in it.
    async fn event_without(&self, other: &str) -> Result<String> {
        self.event_where(|line| {
            line.contains("\"state\":") && !line.contains(other)
        })
        .await
        .with_context(|| format!("wait for the end of {other}"))
    }

    async fn event_where(
        &self,
        expected: impl Fn(&str) -> bool,
    ) -> Result<String> {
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
                if let Some(event) = heard.lines().find(|line| expected(line)) {
                    return Ok(event.to_owned());
                }
            }
            anyhow::bail!("the events ended: {heard}")
        })
        .await?
    }

    /// What Ctrl-C does.
    #[cfg(unix)]
    async fn interrupt(&mut self) -> Result<()> {
        let process = self.child.id().context("running")?.to_string();
        let sent = Command::new("kill")
            .args(["-INT", &process])
            .status()
            .await?;
        assert!(sent.success(), "send the interrupt");
        let ended = timeout(PATIENCE, self.child.wait()).await??;
        assert!(ended.success(), "{ended}");
        Ok(())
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
    let file = serving
        .sources
        .path()
        .join(".grapharch/output/site")
        .join(&link);
    assert_eq!(
        std::fs::read(file)?,
        pdf,
        "the output has the PDF too"
    );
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

/// The site stays in the sources after Ctrl-C, the next run shows it while
/// its first build runs, and nothing of a build remains beside it.
#[cfg(unix)]
#[tokio::test]
async fn the_site_of_the_last_run_is_served_at_once() -> Result<()> {
    let mut serving = Serving::start().await?;
    serving.interrupt().await?;
    let sources = serving.sources;
    let output = sources.path().join(".grapharch/output");
    let guide = output.join("site/guide/index.html");
    assert!(std::fs::read_to_string(&guide)?.contains("First edition."));
    assert!(output.join("documentation.nq").is_file());
    let own = |name: &str| {
        std::fs::read_dir(output.join(".preview"))
            .unwrap()
            .filter(|entry| {
                let entry = entry.as_ref().unwrap().file_name();
                entry.to_string_lossy().starts_with(name)
            })
            .count()
    };
    assert_eq!((own("build-"), own("retired-")), (0, 0));

    write(
        sources.path(),
        "guide.md",
        "# Guide\n\nSecond edition.\n",
    );
    let mut serving = Serving::building(sources).await?;
    // Not the waiting page, whichever build it is.
    assert!(serving.page("guide/").await?.contains("edition."));
    serving
        .until_page_shows("guide/", "Second edition.")
        .await?;

    // A build that fails leaves the files of the last good one.
    write(
        serving.sources.path(),
        "mkdocs.yml",
        "site_name: One\n",
    );
    write(
        serving.sources.path(),
        "mkdocs.yaml",
        "site_name: Two\n",
    );
    serving.event("\"state\":\"failed\"").await?;
    serving.interrupt().await?;
    assert!(std::fs::read_to_string(&guide)?.contains("Second edition."));
    let serving = Serving::of(serving.sources).await?;
    assert!(serving.page("guide/").await?.contains("Second edition."));
    Ok(())
}

/// Ctrl-C during a build leaves nothing of it.
#[cfg(unix)]
#[tokio::test]
async fn an_interrupted_build_leaves_no_files() -> Result<()> {
    let sources = tempfile::tempdir()?;
    write(sources.path(), "README.md", "# Harbour\n");
    let mut serving = Serving::building(sources).await?;
    serving.interrupt().await?;
    let own = serving.sources.path().join(".grapharch/output/.preview");
    for entry in std::fs::read_dir(own)? {
        let name = entry?.file_name().into_string().unwrap();
        assert!(!name.starts_with("build-"), "{name}");
    }
    Ok(())
}

/// What `grapharch serve` says on standard error, up to a total.
#[cfg(unix)]
async fn until_total(
    said: &mut Lines<BufReader<tokio::process::ChildStderr>>,
) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    timeout(PATIENCE, async {
        while let Some(line) = said.next_line().await? {
            let total = line.contains("uality issue");
            lines.push(line);
            if total {
                return Ok(lines);
            }
        }
        anyhow::bail!("no total: {lines:?}")
    })
    .await?
}

/// The total names the report where it is, which is there by then. After a
/// change only the difference is listed.
#[cfg(unix)]
#[tokio::test]
async fn issues_are_listed_once_and_then_what_changed() -> Result<()> {
    let sources = tempfile::tempdir()?;
    let page = |links: &str| {
        write(
            sources.path(),
            "README.md",
            &format!("# Harbour\n\n{links}\n"),
        );
    };
    page("[Quay](quay.md) and [crane](crane.md)");
    let mut child = Serving::command(sources.path())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut said =
        BufReader::new(child.stderr.take().context("piped")?).lines();
    let first = until_total(&mut said).await?.join("\n");
    assert!(
        first.contains("quay.md") && first.contains("crane.md"),
        "{first}"
    );
    let (_, report) = first.split_once("; see ").context("a report")?;
    assert_eq!(
        Path::new(report),
        sources
            .path()
            .canonicalize()?
            .join(".grapharch/output/site/quality-issues.html")
    );
    assert!(Path::new(report).is_file(), "{report}");

    page("[Quay](quay.md) and [buoy](buoy.md)");
    let second = until_total(&mut said).await?.join("\n");
    let (new, solved) = second.split_once("Solved:").context("solved")?;
    assert!(
        new.starts_with("New:") && new.contains("buoy.md"),
        "{second}"
    );
    assert!(solved.contains("crane.md"), "{second}");
    assert!(!second.contains("quay.md"), "{second}");
    Ok(())
}

#[tokio::test]
async fn a_second_process_is_told_where_the_first_one_serves() -> Result<()> {
    let serving = Serving::start().await?;
    let sources = serving.sources.path();
    for command in ["serve", "build"] {
        let second = timeout(
            PATIENCE,
            Command::new(env!("CARGO_BIN_EXE_grapharch"))
                .args([command, "--offline"])
                .arg(sources)
                .output(),
        )
        .await??;
        assert!(!second.status.success());
        let error = String::from_utf8_lossy(&second.stderr).into_owned();
        assert!(
            error.contains(&serving.url) && error.contains("--output"),
            "{error}"
        );
    }
    assert!(serving.page("guide/").await?.contains("First edition."));
    Ok(())
}

/// Neither the output nor the lock and records beside it start a build or
/// become pages, also in an output directory without a hidden name; the
/// configuration does start one.
#[tokio::test]
async fn output_is_no_source_and_configuration_is() -> Result<()> {
    let sources = tempfile::tempdir()?;
    write(sources.path(), "README.md", "# Harbour\n");
    let output = sources.path().join("public");
    let mut child = Serving::command(sources.path())
        .arg("--output")
        .arg(&output)
        .spawn()?;
    let mut lines =
        BufReader::new(child.stdout.take().context("piped")?).lines();
    timeout(PATIENCE, async {
        while let Some(line) = lines.next_line().await? {
            if line.starts_with("Built in ") {
                return Ok(());
            }
        }
        anyhow::bail!("the first build did not end")
    })
    .await??;
    assert!(!sources.path().join(".grapharch").exists());
    write(
        sources.path(),
        "public/site/notes.md",
        "# Not a page\n",
    );
    let another = timeout(Duration::from_secs(5), lines.next_line()).await;
    assert!(another.is_err(), "{another:?}");

    write(
        sources.path(),
        ".grapharch/grapharch.ttl",
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n@prefix dct: \
         <http://purl.org/dc/terms/> .\n<urn:example:site> a \
         ga:SiteOverlay ; dct:title \"Quay\" .\n",
    );
    let line = timeout(PATIENCE, lines.next_line()).await??;
    assert!(
        line.is_some_and(|line| line.starts_with("Built in ")),
        "a changed configuration starts a build"
    );
    let home = std::fs::read_to_string(output.join("site/index.html"))?;
    assert!(home.contains("Quay"));
    assert!(!home.contains("Not a page"));
    Ok(())
}

#[tokio::test]
async fn without_watching_a_failed_build_ends_the_run() -> Result<()> {
    let sources = tempfile::tempdir()?;
    write(sources.path(), "mkdocs.yml", "site_name: One\n");
    write(sources.path(), "mkdocs.yaml", "site_name: Two\n");
    let status = timeout(
        PATIENCE,
        Serving::command(sources.path()).arg("--no-watch").status(),
    )
    .await??;
    assert!(!status.success());
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn a_site_with_specifications_is_rebuilt_over_an_existing_output()
-> Result<()> {
    const ROUTE: &str = "spec/finance/";
    let build = async |sources: &Path| -> Result<()> {
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(sources)
            .output()
            .await?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(())
    };
    let sources = tempfile::tempdir()?;
    site_fixture::copy(
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/chapters/specs-single"
        )),
        sources.path(),
    );
    let page = sources
        .path()
        .join(".grapharch/output/site/spec/finance/index.html");
    let model =
        std::fs::read_to_string(sources.path().join("model/finance.ttl"))?;
    let define = |definition: &str| {
        model.replace("A record of money held for a party.", definition)
    };

    // Over the output of a build.
    build(sources.path()).await?;
    write(
        sources.path(),
        "model/finance.ttl",
        &define("Changed before the preview."),
    );
    let mut serving = Serving::of(sources).await?;
    serving
        .until_page_shows(ROUTE, "Changed before the preview.")
        .await?;
    write(
        serving.sources.path(),
        "model/finance.ttl",
        &define("Changed during the preview."),
    );
    serving
        .until_page_shows(ROUTE, "Changed during the preview.")
        .await?;
    serving.interrupt().await?;

    // Over the output of a preview, by the next one and by a build.
    write(
        serving.sources.path(),
        "model/finance.ttl",
        &define("Changed between previews."),
    );
    let mut serving = Serving::of(serving.sources).await?;
    serving
        .until_page_shows(ROUTE, "Changed between previews.")
        .await?;
    serving.interrupt().await?;
    write(
        serving.sources.path(),
        "model/finance.ttl",
        &define("Changed after the preview."),
    );
    build(serving.sources.path()).await?;
    assert!(
        std::fs::read_to_string(page)?.contains("Changed after the preview.")
    );
    Ok(())
}

/// Both branches have the same files, and Git keeps its own elsewhere, so
/// nothing beneath the sources changes.
#[tokio::test]
async fn another_branch_is_another_edition() -> Result<()> {
    let sources = tempfile::tempdir()?;
    let elsewhere = tempfile::tempdir()?;
    harbour::write(sources.path(), &harbour::separate())?;
    let directory = sources.path().to_owned();
    let git = |arguments: &[&str]| -> Result<()> {
        let done = std::process::Command::new("git")
            .current_dir(&directory)
            .args(["-c", "user.name=A", "-c", "user.email=a@example.org"])
            .args(["-c", "commit.gpgsign=false"])
            .args(arguments)
            .output()?;
        anyhow::ensure!(done.status.success(), "{done:?}");
        Ok(())
    };
    let separate = elsewhere.path().join("git");
    git(&[
        "init",
        "--quiet",
        "-b",
        "trunk",
        "--separate-git-dir",
        separate.to_str().context("a UTF-8 path")?,
    ])?;
    git(&["add", "."])?;
    git(&["commit", "--quiet", "-m", "one"])?;
    git(&["update-ref", "refs/remotes/origin/trunk", "HEAD"])?;
    git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/trunk",
    ])?;
    let serving = Serving::of(sources).await?;
    serving
        .until_page_shows("", "pdf/example-spec-pdf.pdf")
        .await?;
    git(&["checkout", "--quiet", "-b", "quay"])?;
    serving
        .until_page_shows("", "pdf/example-spec-pdf-quay.pdf")
        .await?;
    git(&["checkout", "--quiet", "trunk"])?;
    serving
        .until_page_shows("", "pdf/example-spec-pdf.pdf")
        .await
}

/// A preview goes on without a repository that cannot be read, says so, and
/// asks for it again at the next change.
#[tokio::test]
async fn a_repository_that_cannot_be_read_is_asked_again() -> Result<()> {
    let elsewhere = tempfile::tempdir()?;
    let repository = elsewhere.path().join("berths");
    let sources = tempfile::tempdir()?;
    write(sources.path(), "index.md", "# Harbour\n");
    let named =
        oxrdf::Literal::new_simple_literal(repository.to_string_lossy());
    write(
        sources.path(),
        "grapharch.ttl",
        &format!(
            r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <https://example.org/harbour#> .
ex:site a ga:Project ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:target ex:website ; ga:collector ex:berths .
ex:scope a ga:Scope .
ex:profile a ga:Profile ; ga:theme ga:EkgfProjectTheme ;
  ga:umbrellaSource ex:family .
ex:website a ga:Target ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:profile ex:profile ; ga:renderer ga:WebsiteRenderer ;
  ga:destination "site" .
ex:berths a ga:CollectorUse ; ga:collectorType ga:GitRdfFileCollector ;
  ga:source {named} ; ga:sourcePath "berths.ttl" ; ga:gitRef "main" .
ex:family a ga:UmbrellaSource ; ga:source ".grapharch/umbrella.ttl" .
"#
        ),
    );
    let serving = Serving::of(sources).await?;
    assert!(serving.page("").await?.contains("Harbour"));
    let issues = serving.page("quality-issues.html").await?;
    assert!(
        issues.contains("The preview goes on without"),
        "{issues}"
    );
    assert!(issues.contains("harbour#berths"), "{issues}");
    assert!(issues.contains("harbour#family"), "{issues}");

    write(
        &repository,
        "berths.ttl",
        "<urn:harbour:berth> a <urn:harbour:Berth> .",
    );
    for arguments in [
        vec!["init", "-b", "main"],
        vec!["config", "user.name", "Fixture"],
        vec!["config", "user.email", "fixture@example.org"],
        vec!["add", "."],
        vec!["commit", "-m", "fixture"],
    ] {
        let done = Command::new("git")
            .arg("-C")
            .arg(&repository)
            .args(arguments)
            .output()
            .await?;
        assert!(done.status.success(), "fixture git failed");
    }
    write(
        serving.sources.path(),
        "index.md",
        "# Harbour\n\nOpen.\n",
    );
    serving.until_page_shows("", "Open.").await?;
    let issues = serving.page("quality-issues.html").await?;
    assert!(!issues.contains("harbour#berths"), "{issues}");
    assert!(issues.contains("harbour#family"), "{issues}");
    Ok(())
}
