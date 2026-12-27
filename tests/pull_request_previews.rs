//! Open pull requests are published as previews beside the versions.
use {
    anyhow::Result,
    std::{path::Path, process::Output},
    tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        process::Command,
    },
};

#[allow(dead_code, reason = "this test reads only the plan")]
#[path = "support/output_plan.rs"]
mod output_plan;
#[path = "support/site_fixture.rs"]
mod site_fixture;
use site_fixture::{page, prepare, texts};

async fn git(source: &Path, arguments: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(source)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(arguments)
        .output()
        .await?;
    assert!(
        output.status.success(),
        "git {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// A repository that publishes `main` and its open pull requests, with the
/// branches `good` and `broken`.
struct Repository {
    root:   tempfile::TempDir,
    good:   String,
    broken: String,
}

impl Repository {
    async fn new() -> Result<Self> { Self::publishing("\"main\"").await }

    /// The repository that publishes `versions` beside the previews.
    async fn publishing(versions: &str) -> Result<Self> {
        let (root, source) = prepare("specs-versions")?;
        let definitions = source.join("publication/draft.ttl");
        let declared = std::fs::read_to_string(&definitions)?;
        let (kept, _) = declared
            .split_once("<urn:test:spec> ga:contentRevision")
            .expect("the fixture declares its revisions");
        std::fs::write(
            &definitions,
            format!(
                "{kept}<urn:test:spec> ga:contentRevision \
                 ga:OpenPullRequests, {versions} .\n"
            ),
        )?;
        git(&source, &["init", "-q", "-b", "main"]).await?;
        git(&source, &[
            "remote",
            "add",
            "origin",
            "https://github.com/example/finance.git",
        ])
        .await?;
        git(&source, &["add", "."]).await?;
        git(&source, &["commit", "-q", "-m", "main"]).await?;
        git(&source, &["checkout", "-q", "-b", "good"]).await?;
        let status = source.join("publication/status.md");
        std::fs::write(&status, "Text of the pull request.\n")?;
        git(&source, &["commit", "-q", "-a", "-m", "good"]).await?;
        let good = git(&source, &["rev-parse", "HEAD"]).await?;
        git(&source, &[
            "checkout", "-q", "-b", "broken", "main",
        ])
        .await?;
        std::fs::remove_file(source.join("publication/status.md"))?;
        git(&source, &["commit", "-q", "-a", "-m", "broken"]).await?;
        let broken = git(&source, &["rev-parse", "HEAD"]).await?;
        git(&source, &["checkout", "-q", "main"]).await?;
        Ok(Self { root, good, broken })
    }

    fn site(&self) -> std::path::PathBuf {
        self.root.path().join("output/site")
    }

    /// Build with `api` as GitHub's API.
    async fn build(&self, api: &str, arguments: &[&str]) -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .arg("build")
            .args(arguments)
            .arg(self.root.path().join("source"))
            .arg("--output")
            .arg(self.root.path().join("output"))
            .env("GITHUB_API_URL", api)
            .env_remove("GITHUB_TOKEN")
            .env_remove("GH_TOKEN")
            .output()
            .await?)
    }

    fn request(&self, number: u64, branch: &str, commit: &str) -> String {
        Self::record(number, branch, commit, "User", "example/finance")
    }

    fn record(
        number: u64,
        branch: &str,
        commit: &str,
        author: &str,
        head: &str,
    ) -> String {
        format!(
            r#"{{"number":{number},"title":"The {branch} change","user":{{"type":"{author}"}},"head":{{"ref":"{branch}","sha":"{commit}","repo":{{"full_name":"{head}"}}}},"base":{{"repo":{{"full_name":"example/finance"}}}}}}"#
        )
    }
}

/// Serve `pulls` as the open pull requests, and nothing else.
async fn github(pulls: Option<String>) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = format!("http://{}/", listener.local_addr()?);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                match stream.read(&mut buffer).await {
                    Ok(count) if count > 0 => {
                        request.extend_from_slice(&buffer[..count]);
                    },
                    _ => break,
                }
            }
            let listed =
                request.starts_with(b"GET /repos/example/finance/pulls?");
            let (status, body) = match &pulls {
                Some(pulls) if listed => ("200 OK", pulls.as_str()),
                _ => ("404 Not Found", "{}"),
            };
            let _ = stream
                .write_all(
                    format!(
                        "HTTP/1.1 {status}\r\nContent-Type: \
                         application/json\r\nContent-Length: \
                         {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await;
        }
    });
    Ok(address)
}

#[tokio::test]
async fn open_pull_requests_are_previews_beside_the_versions() -> Result<()> {
    let repository = Repository::new().await?;
    let api = github(Some(format!(
        "[{},{},{},{},{}]",
        repository.request(3, "good", &repository.good),
        repository.request(4, "broken", &repository.broken),
        repository.request(5, "main", &repository.good),
        Repository::record(
            6,
            "bump",
            &repository.good,
            "Bot",
            "example/finance"
        ),
        Repository::record(
            7,
            "theirs",
            &repository.good,
            "User",
            "other/finance"
        ),
    )))
    .await?;
    let output = repository.build(&api, &[]).await?;
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
    let site = repository.site();
    assert_eq!(texts(&page(&site, "spec"), "main h3"), [
        "main",
        "PR #3: The good change"
    ]);
    let preview = site.join("spec/finance/pr-3/index.html");
    assert!(
        std::fs::read_to_string(preview)?.contains("Text of the pull request.")
    );
    let plan = output_plan::planned(&repository.root.path().join("output"))?;
    let editions: Vec<_> = plan
        .values()
        .filter(|output| output.path().contains("spec/finance/pr-3"))
        .map(output_plan::Planned::edition)
        .collect();
    assert!(
        !editions.is_empty(),
        "the preview is planned: {plan:?}"
    );
    assert!(
        editions.iter().all(|edition| *edition == Some("pr-3")),
        "{plan:?}"
    );
    for (number, reason) in [
        (4, "status.md"),
        (5, "its branch is published as a version"),
        (6, "a bot opened it"),
        (7, "it comes from a fork"),
    ] {
        assert!(!site.join(format!("spec/finance/pr-{number}")).exists());
        let line = log
            .lines()
            .find(|line| {
                line.starts_with(&format!(
                    "note: pull request #{number} has no preview"
                ))
            })
            .unwrap_or_else(|| panic!("#{number} is not reported: {log}"));
        assert!(line.contains(reason), "{line}");
    }
    Ok(())
}

#[tokio::test]
async fn a_preview_is_beside_a_version_that_states_its_address() -> Result<()> {
    let repository = Repository::publishing(
        "<urn:test:main> .\n<urn:test:main> a ga:ContentRevision ; ga:gitRef \
         \"main\" ; ga:thisVersion <https://example.org/finance/spec/main/>",
    )
    .await?;
    let api = github(Some(format!(
        "[{}]",
        repository.request(3, "good", &repository.good)
    )))
    .await?;
    let output = repository.build(&api, &[]).await?;
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
    for version in ["main", "pr-3"] {
        let page = repository.site().join(format!("spec/{version}/index.html"));
        assert!(
            std::fs::read_to_string(page)?.contains(&format!(
                "https://example.org/finance/spec/{version}/"
            )),
            "{version}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_preview_leaves_a_website_address_to_the_version() -> Result<()> {
    let repository = Repository::publishing(
        "\"main\" .\n<https://example.org/finance/> ga:routeAlias \"/money/\" \
         .\n<urn:test:spec:specification> ga:routeAlias \"/finance/\"",
    )
    .await?;
    let api = github(Some(format!(
        "[{}]",
        repository.request(3, "good", &repository.good)
    )))
    .await?;
    let output = repository.build(&api, &[]).await?;
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
    let site = repository.site();
    assert!(site.join("spec/finance/pr-3/index.html").is_file());
    for alias in ["finance", "money"] {
        assert!(
            std::fs::read_to_string(site.join(alias).join("index.html"))?
                .contains("spec/finance/main/"),
            "{alias}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_unreadable_list_fails_the_build_after_the_rest_is_written()
-> Result<()> {
    let api = github(None).await?;
    for arguments in [&[][..], &["--offline"]] {
        let repository = Repository::new().await?;
        let output = repository.build(&api, arguments).await?;
        let log = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{log}");
        assert!(
            log.contains("list the open pull requests of example/finance"),
            "{log}"
        );
        assert!(
            log.lines().last().is_some_and(|line| {
                line.starts_with(
                    "error: the build failed because it could not read the \
                     open pull requests.",
                )
            }),
            "{log}"
        );
        assert!(
            repository
                .site()
                .join("spec/finance/main/index.html")
                .is_file(),
            "{log}"
        );
    }
    Ok(())
}

/// The website lists every version before it is rendered, so it is built
/// again without a preview that then turns out to fail.
#[tokio::test]
async fn a_strict_build_leaves_out_a_preview_with_errors() -> Result<()> {
    let repository = Repository::new().await?;
    let source = repository.root.path().join("source");
    git(&source, &["checkout", "-q", "-b", "invalid"]).await?;
    std::fs::write(source.join("model/finance.ttl"), "not Turtle")?;
    git(&source, &["commit", "-q", "-a", "-m", "invalid"]).await?;
    let invalid = git(&source, &["rev-parse", "HEAD"]).await?;
    git(&source, &["checkout", "-q", "main"]).await?;
    let api = github(Some(format!(
        "[{},{}]",
        repository.request(3, "good", &repository.good),
        repository.request(4, "invalid", &invalid),
    )))
    .await?;
    let output = repository.build(&api, &["--strict"]).await?;
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
    assert!(
        log.contains("note: pull request #4 has no preview"),
        "{log}"
    );
    let site = repository.site();
    assert_eq!(texts(&page(&site, "spec"), "main h3"), [
        "main",
        "PR #3: The good change"
    ]);
    assert!(!site.join("spec/finance/pr-4").exists());
    Ok(())
}
