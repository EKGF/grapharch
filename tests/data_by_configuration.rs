//! A file that is only data stays data, whatever configures the website: a
//! GraphArch term or resource in it that is unknown, incomplete or wrong is
//! reported, and the rest of the file is published. A mistake in the
//! project's own definitions ends the build.
#[path = "support/http.rs"]
mod http;

use {
    anyhow::{Result, ensure},
    std::{path::Path, process::Output},
    tokio::{io::AsyncWriteExt, net::TcpListener, process::Command},
};

const PREFIXES: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix ex: <https://example.org/harbour#> .
"#;
const UNKNOWN: &str = "unknown-grapharch-term";
const UNUSABLE: &str = "unusable-grapharch-resource";
/// What is wrong with a data file, and the kind of issue that reports it.
const MISTAKES: [(&str, &str); 5] = [
    ("ex:Berth ga:invented \"x\" .", UNKNOWN),
    ("ex:thing a ga:Invented .", UNKNOWN),
    ("ex:thing a ga:Placement .", UNUSABLE),
    ("ex:thing a ga:Fragment .", UNUSABLE),
    (
        "ex:thing a ga:Showcase ; ga:gitCommit \"abc\" .",
        UNUSABLE,
    ),
];
const DATA: &str = "ex:Berth a owl:Class ; rdfs:label \"Berth\" .";
const OVERLAY: &str = "ex:site a ga:SiteOverlay ; dct:title \"Harbour\" .";
const PROJECT: &str = r#"
ex:site a ga:Project ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:target ex:website .
ex:scope a ga:Scope . ex:profile a ga:Profile .
ex:website a ga:Target ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:profile ex:profile ; ga:renderer ga:WebsiteRenderer ;
  ga:destination "site" .
"#;

/// A source directory with these files, each a path and its statements.
async fn sources(files: &[(&str, &str)]) -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    std::fs::create_dir_all(source.join("data"))?;
    async_fs_io::write_bytes(source.join("index.md"), b"# Harbour\n").await?;
    for (path, statements) in files {
        let path = source.join(path);
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let text = if path.extension().is_some_and(|ext| ext == "ttl") {
            format!("{PREFIXES}{statements}\n")
        } else {
            (*statements).to_owned()
        };
        async_fs_io::write_bytes(path, text.as_bytes()).await?;
    }
    Ok(root)
}

async fn build(root: &Path, offline: bool) -> Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
    command.args(["build", "--verbose"]);
    if offline {
        command.arg("--offline");
    }
    Ok(command
        .arg(root.join("source"))
        .arg("--output")
        .arg(root.join("output"))
        .current_dir(root)
        .output()
        .await?)
}

/// Whether a page of the website built in `root`, other than the report of
/// its issues, contains `text`.
fn shows(root: &Path, text: &str) -> Result<bool> {
    let mut pages = vec![root.join("output/site")]; // bounded: one small site.
    while let Some(at) = pages.pop() {
        if at.is_dir() {
            for entry in std::fs::read_dir(at)? {
                pages.push(entry?.path());
            }
        } else if at.extension().is_some_and(|kind| kind == "html") &&
            !at.ends_with("quality-issues.html") &&
            String::from_utf8_lossy(&std::fs::read(&at)?).contains(text)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Every mistake in `data/berths.ttl` is one issue that names the file.
async fn stays_data(configuration: Option<&str>) -> Result<()> {
    for ontology in ["", "ex: a owl:Ontology ; rdfs:label \"Harbour terms\" . "]
    {
        for (mistake, code) in MISTAKES {
            let data = format!("{ontology}{DATA} {mistake}");
            let mut files = vec![("data/berths.ttl", data.as_str())]; // bounded: two.
            if let Some(configuration) = configuration {
                files.push(("grapharch.ttl", configuration));
            }
            let root = sources(&files).await?;
            let output = build(root.path(), true).await?;
            let messages = String::from_utf8_lossy(&output.stderr);
            ensure!(
                output.status.success(),
                "{ontology}{mistake}: {messages}"
            );
            let issues: Vec<&str> = messages
                .lines()
                .filter(|line| line.contains(code))
                .collect(); // bounded: the issues of one small site.
            ensure!(
                issues.len() == 1 && issues[0].contains("berths.ttl"),
                "{ontology}{mistake}: {issues:?} in {messages}"
            );
            ensure!(
                shows(root.path(), "Berth")?,
                "{ontology}{mistake}: the rest of the file is published"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn data_stays_data_without_configuration() -> Result<()> {
    stays_data(None).await
}

#[tokio::test]
async fn data_stays_data_with_a_site_overlay() -> Result<()> {
    stays_data(Some(OVERLAY)).await
}

#[tokio::test]
async fn data_stays_data_with_a_project() -> Result<()> {
    stays_data(Some(PROJECT)).await
}

/// The project names a source of data, which is still data.
fn collecting(configuration: &str, collector: &str) -> String {
    format!(
        "{configuration} ex:site ga:collector ex:source . ex:source a \
         ga:CollectorUse ; {collector} ."
    )
}

#[tokio::test]
async fn data_that_a_project_names_stays_data() -> Result<()> {
    let collector =
        "ga:collectorType ga:RdfFileCollector ; ga:source \"data/berths.ttl\"";
    for configuration in [OVERLAY, PROJECT] {
        let configuration = collecting(configuration, collector);
        for (mistake, code) in MISTAKES {
            let data = format!("{DATA} {mistake}");
            let root = sources(&[
                ("grapharch.ttl", &configuration),
                ("data/berths.ttl", &data),
            ])
            .await?;
            let output = build(root.path(), true).await?;
            let messages = String::from_utf8_lossy(&output.stderr);
            ensure!(
                output.status.success(),
                "{configuration} {mistake}: {messages}"
            );
            ensure!(
                messages.lines().any(|line| {
                    line.contains(code) && line.contains("berths.ttl")
                }),
                "{configuration} {mistake}: {messages}"
            );
        }
    }
    Ok(())
}

/// Serve `body` as Turtle to every request.
async fn serve(body: String) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/berths.ttl", listener.local_addr()?);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            http::read_request_headers(&mut socket).await?;
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: \
                 text/turtle\r\nContent-Length: {}\r\nConnection: \
                 close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(answer.as_bytes()).await?;
        }
        anyhow::Ok(())
    });
    Ok(url)
}

#[tokio::test]
async fn data_from_a_url_stays_data() -> Result<()> {
    for configuration in [OVERLAY, PROJECT] {
        for (mistake, code) in MISTAKES {
            let url = serve(format!("{PREFIXES}{DATA} {mistake}\n")).await?;
            let configuration = collecting(
                configuration,
                &format!(
                    "ga:collectorType ga:RdfUrlCollector ; ga:source \
                     \"{url}\" ; ga:format \"text/turtle\""
                ),
            );
            let root = sources(&[("grapharch.ttl", &configuration)]).await?;
            let output = build(root.path(), false).await?;
            let messages = String::from_utf8_lossy(&output.stderr);
            ensure!(
                output.status.success(),
                "{configuration} {mistake}: {messages}"
            );
            ensure!(
                messages
                    .lines()
                    .any(|line| line.contains(code) && line.contains(&url)),
                "{configuration} {mistake}: {messages}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn data_from_git_stays_data() -> Result<()> {
    for (mistake, code) in MISTAKES {
        let git = tempfile::tempdir()?;
        async_fs_io::write_bytes(
            git.path().join("berths.ttl"),
            format!("{PREFIXES}{DATA} {mistake}\n").as_bytes(),
        )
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
        for configuration in [OVERLAY, PROJECT] {
            let location = oxrdf::Literal::new_simple_literal(
                git.path().to_string_lossy(),
            );
            let configuration = collecting(
                configuration,
                &format!(
                    "ga:collectorType ga:GitRdfFileCollector ; ga:source \
                     {location} ; ga:sourcePath \"berths.ttl\" ; ga:gitRef \
                     \"main\""
                ),
            );
            let root = sources(&[("grapharch.ttl", &configuration)]).await?;
            let output = build(root.path(), false).await?;
            let messages = String::from_utf8_lossy(&output.stderr);
            ensure!(
                output.status.success(),
                "{configuration} {mistake}: {messages}"
            );
            ensure!(
                messages.lines().any(|line| line.contains(code)),
                "{configuration} {mistake}: {messages}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn an_owl_document_stays_data_too() -> Result<()> {
    let ontology = "Prefix(:=<https://example.org/harbour#>)\n\
        Prefix(ga:=<https://ekgf.org/ontology/grapharch#>)\n\
        Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)\n\
        Ontology(<https://example.org/harbour>\n\
        Declaration(Class(:Berth))\n\
        AnnotationAssertion(rdfs:label :Berth \"Berth\")\n\
        AnnotationAssertion(ga:invented :Berth \"x\")\n)\n";
    // A project with a target finds only Turtle files by itself.
    let naming = collecting(
        PROJECT,
        "ga:collectorType ga:OwlFileCollector ; ga:source \"data/berths.ofn\"",
    );
    for configuration in [None, Some(OVERLAY), Some(naming.as_str())] {
        let mut files = vec![("data/berths.ofn", ontology)]; // bounded: two.
        if let Some(configuration) = configuration {
            files.push(("grapharch.ttl", configuration));
        }
        let root = sources(&files).await?;
        let output = build(root.path(), true).await?;
        let messages = String::from_utf8_lossy(&output.stderr);
        ensure!(
            output.status.success(),
            "{configuration:?}: {messages}"
        );
        ensure!(
            messages.lines().any(|line| {
                line.contains(UNKNOWN) && line.contains("berths.ofn")
            }),
            "{configuration:?}: {messages}"
        );
    }
    Ok(())
}

/// The definitions of the project are `grapharch.ttl`, the other files in
/// `.grapharch/` and the files that one of these names.
#[tokio::test]
async fn a_mistake_in_the_definitions_ends_the_build() -> Result<()> {
    for configuration in [OVERLAY, PROJECT] {
        for (mistake, code) in MISTAKES
            .into_iter()
            .chain([("ex:site ga:invented \"x\" .", UNKNOWN)])
        {
            let own = format!("{configuration} {mistake}");
            let naming = format!(
                "{configuration} ex:site ga:definitions \"more/terms.ttl\" ."
            );
            for (files, wrong) in [
                (
                    vec![("grapharch.ttl", own.as_str())],
                    "grapharch.ttl",
                ),
                (
                    vec![
                        (".grapharch/grapharch.ttl", configuration),
                        (".grapharch/more.ttl", mistake),
                    ],
                    "more.ttl",
                ),
                (
                    vec![
                        ("grapharch.ttl", naming.as_str()),
                        ("more/terms.ttl", mistake),
                    ],
                    "more/terms.ttl",
                ),
            ] {
                let root = sources(&files).await?;
                let output = build(root.path(), true).await?;
                let messages = String::from_utf8_lossy(&output.stderr);
                ensure!(
                    !output.status.success(),
                    "{wrong}, {configuration} {mistake}: {messages}"
                );
                let error = messages
                    .lines()
                    .filter(|line| line.contains("error"))
                    .collect::<Vec<_>>() // bounded: one small site.
                    .join("\n");
                ensure!(
                    (error.contains(wrong) || code == UNUSABLE) &&
                        !error.contains("urn:grapharch:project"),
                    "{wrong}, {configuration} {mistake}: {error}"
                );
            }
        }
    }
    Ok(())
}
