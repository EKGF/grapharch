//! A Git repository or an umbrella document that the project names, but that
//! cannot be read, ends the build: its pages would be missing without a word.
//! The error says what is missing, which file names it and why it could not be
//! read. A mistake in a file that could be read is an issue.
#[path = "support/http.rs"]
mod http;

use {
    anyhow::{Context, Result, ensure},
    oxrdf::Literal,
    std::{path::Path, process::Output},
    tokio::{io::AsyncWriteExt, net::TcpListener, process::Command},
};

const PREFIXES: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <https://example.org/harbour#> .
"#;
const OVERLAY: &str = "ex:site a ga:SiteOverlay ; dct:title \"Harbour\" .";
const PROJECT: &str = r#"
ex:site a ga:Project ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:target ex:website .
ex:scope a ga:Scope . ex:profile a ga:Profile .
ex:website a ga:Target ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:profile ex:profile ; ga:renderer ga:WebsiteRenderer ;
  ga:destination "site" .
"#;
const REFERENCE: &str = "https://example.org/harbour#elsewhere";

/// The website of `definitions`, with its own page.
async fn build(definitions: &str) -> Result<Output> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    std::fs::create_dir(&source)?;
    async_fs_io::write_bytes(source.join("index.md"), b"# Harbour\n").await?;
    async_fs_io::write_bytes(
        source.join("grapharch.ttl"),
        format!("{PREFIXES}{definitions}\n").as_bytes(),
    )
    .await?;
    Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--verbose"])
        .arg(source)
        .arg("--output")
        .arg(root.path().join("output"))
        .current_dir(root.path())
        .output()
        .await?)
}

/// Collects `path` at `reference` of the Git repository at `repository`.
fn collecting(repository: &Path, path: &str, reference: &str) -> String {
    let repository = Literal::new_simple_literal(repository.to_string_lossy());
    format!(
        "ex:site ga:collector ex:elsewhere . ex:elsewhere a ga:CollectorUse ; \
         ga:collectorType ga:GitRdfFileCollector ; ga:source {repository} ; \
         ga:sourcePath \"{path}\" ; ga:gitRef \"{reference}\" ."
    )
}

/// Shows the umbrella document at `source`.
fn under(source: &str) -> String {
    format!(
        "ex:profile ga:theme ga:EkgfProjectTheme ; ga:umbrellaSource \
         ex:elsewhere . ex:elsewhere a ga:UmbrellaSource ; ga:source \
         \"{source}\" ."
    )
}

/// A Git repository with `berths.ttl`.
async fn repository(berths: &str) -> Result<tempfile::TempDir> {
    let git = tempfile::tempdir()?;
    async_fs_io::write_bytes(git.path().join("berths.ttl"), berths.as_bytes())
        .await?;
    for arguments in [
        vec!["init", "-b", "main"],
        vec!["config", "user.name", "Fixture"],
        vec!["config", "user.email", "fixture@example.org"],
        vec!["add", "."],
        vec!["commit", "-m", "fixture"],
    ] {
        let done = Command::new("git")
            .arg("-C")
            .arg(git.path())
            .args(arguments)
            .output()
            .await?;
        ensure!(done.status.success(), "fixture git failed");
    }
    Ok(git)
}

/// The build of `definitions` ends with an error that names `missing`, the
/// place that names it, and `cause`.
async fn ends(definitions: &str, missing: &str, cause: &str) -> Result<()> {
    let output = build(definitions).await?;
    let messages = String::from_utf8_lossy(&output.stderr);
    ensure!(
        !output.status.success(),
        "{definitions}: {messages}"
    );
    let error = messages
        .split_once("rror: ")
        .with_context(|| format!("no error: {messages}"))?
        .1;
    for part in [missing, REFERENCE, "grapharch.ttl", cause] {
        ensure!(
            error.contains(part),
            "{definitions}: no {part:?} in {error}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_unreadable_git_repository_ends_the_build() -> Result<()> {
    let git = repository("").await?;
    let nowhere = git.path().join("nowhere");
    for configuration in [OVERLAY, PROJECT] {
        for (repository, path, reference, cause) in [
            (nowhere.as_path(), "berths.ttl", "main", "nowhere"),
            (git.path(), "berths.ttl", "winter", "winter"),
            (git.path(), "cranes.ttl", "main", "cranes.ttl"),
        ] {
            let collector = collecting(repository, path, reference);
            ends(
                &format!("{configuration} {collector}"),
                &format!("{path} at {reference} of "),
                cause,
            )
            .await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn an_unreadable_umbrella_document_ends_the_build() -> Result<()> {
    let missing = ".grapharch/umbrella.ttl";
    ends(
        &format!("{PROJECT} {}", under(missing)),
        missing,
        "os error",
    )
    .await?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/umbrella.ttl", listener.local_addr()?);
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await?;
        http::read_request_headers(&mut socket).await?;
        socket
            .write_all(
                b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: \
                  0\r\nConnection: close\r\n\r\n",
            )
            .await?;
        anyhow::Ok(())
    });
    ends(&format!("{PROJECT} {}", under(&url)), &url, "503").await?;
    server.await?
}

#[tokio::test]
async fn a_mistake_in_a_file_from_git_is_an_issue() -> Result<()> {
    let git = repository("<urn:harbour:berth> a ").await?;
    for configuration in [OVERLAY, PROJECT] {
        let collector = collecting(git.path(), "berths.ttl", "main");
        let output = build(&format!("{configuration} {collector}")).await?;
        let messages = String::from_utf8_lossy(&output.stderr);
        ensure!(
            output.status.success(),
            "{configuration}: {messages}"
        );
        ensure!(
            messages.contains("collection-failed"),
            "{configuration}: {messages}"
        );
    }
    Ok(())
}
