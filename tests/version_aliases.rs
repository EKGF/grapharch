//! Earlier addresses of a version keep working: pages redirect, and files
//! that programs read are there.
use {
    anyhow::{Context, Result},
    std::path::{Path, PathBuf},
    tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        process::Command,
    },
};

#[path = "support/site_fixture.rs"]
mod site_fixture;
use site_fixture::{Built, build_prepared, page, prepare, texts};

const RDF_TARGET: &str = r#"
<urn:test:spec> ga:target <urn:test:rdf> .
<urn:test:rdf> a ga:Target ; ga:renderer ga:RdfRenderer ;
    ga:destination "rdf" ; ga:slug "finance" ;
    ga:rdfSource <urn:test:spec:ontology> ; ga:rdfFormat ga:SourceTextFormat .
"#;

async fn git(directory: &Path, arguments: &[&str]) -> Result<()> {
    let status = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(arguments)
        .status()
        .await?;
    anyhow::ensure!(status.success(), "git {arguments:?}");
    Ok(())
}

/// The versions `main` and `v1`, with `statements` about them.
async fn repository(statements: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    let (root, source) = prepare("specs-versions")?;
    let definitions = source.join("publication/draft.ttl");
    let declared = std::fs::read_to_string(&definitions)?;
    let (kept, _) = declared
        .split_once("<urn:test:spec> ga:contentRevision")
        .context("the fixture declares its revisions")?;
    std::fs::write(
        &definitions,
        format!(
            "{kept}{RDF_TARGET}<urn:test:spec> ga:contentRevision \
             <urn:test:main>, \"v1\" .\n<urn:test:main> a ga:ContentRevision \
             ; ga:gitRef \"main\" .\n{statements}\n"
        ),
    )?;
    git(&source, &["init", "-q", "-b", "main"]).await?;
    git(&source, &["add", "."]).await?;
    git(&source, &["commit", "-q", "-m", "release"]).await?;
    git(&source, &["tag", "v1"]).await?;
    Ok((root, source))
}

async fn built(statements: &str) -> Result<Built> {
    let (root, source) = repository(statements).await?;
    build_prepared(root, source).await
}

/// The page that the redirect at `file` leads to.
fn target(site: &Path, file: &str) -> Result<PathBuf> {
    let html = std::fs::read_to_string(site.join(file))
        .with_context(|| file.to_owned())?;
    let (_, rest) = html
        .split_once("<link rel=\"canonical\" href=\"")
        .with_context(|| format!("{file} has no canonical link: {html}"))?;
    let (href, _) = rest.split_once('"').context("a quoted link")?;
    // A reader keeps the fragment, such as the term they came for.
    assert!(
        html.contains("target.hash=location.hash"),
        "{html}"
    );
    let folder = site.join(file).parent().context("a folder")?.join(href);
    Ok(folder.join("index.html").canonicalize()?)
}

/// Serve the files of `site` as a static host does.
async fn host(site: PathBuf) -> Result<std::net::SocketAddr> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut buffer = [0; 1024];
            while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                match stream.read(&mut buffer).await {
                    Ok(count) if count > 0 => {
                        request.extend_from_slice(&buffer[..count]);
                    },
                    _ => break,
                }
            }
            let request = String::from_utf8_lossy(&request).into_owned();
            let path = request.split(' ').nth(1).unwrap_or("/");
            let (status, body) =
                match std::fs::read(site.join(path.trim_start_matches('/'))) {
                    Ok(body) => ("200 OK", body),
                    Err(_) => ("404 Not Found", Vec::new()),
                };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: \
                 close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&body).await;
        }
    });
    Ok(address)
}

/// What a client that follows no page gets at `path`.
async fn get(
    address: std::net::SocketAddr,
    path: &str,
) -> Result<(String, Vec<u8>)> {
    let mut stream = TcpStream::connect(address).await?;
    stream
        .write_all(
            format!(
                "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: \
                 close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await?;
    let head = response
        .windows(4)
        .position(|end| end == b"\r\n\r\n")
        .context("a response has a head")?;
    let status = String::from_utf8_lossy(&response[..head])
        .lines()
        .next()
        .context("a status line")?
        .to_owned();
    Ok((status, response[head + 4..].to_vec()))
}

#[tokio::test]
async fn earlier_addresses_of_a_version_lead_to_it() -> Result<()> {
    let built = built(
        "<urn:test:main> ga:routeAlias \"/spec/\", \"/spec/archive/1.0/\" \
         .\n<urn:test:spec:specification> ga:routeAlias \"specification/\" \
         .\n<urn:test:rdf> ga:routeAlias \"./\" .",
    )
    .await?;
    let site = built.site();
    let main = site.join("spec/finance/main/index.html").canonicalize()?;
    let first = site.join("spec/finance/v1/index.html").canonicalize()?;
    for (alias, version) in [
        ("spec/index.html", &main),
        ("spec/specification/index.html", &main),
        ("spec/archive/1.0/index.html", &main),
        ("spec/archive/1.0/specification/index.html", &main),
        (
            "spec/finance/main/specification/index.html",
            &main,
        ),
        ("spec/finance/v1/specification/index.html", &first),
    ] {
        assert_eq!(&target(&site, alias)?, version, "{alias}");
    }

    // Programs get the file itself.
    let ontology = std::fs::read(built.source.join("model/finance.ttl"))?;
    let address = host(site.clone()).await?;
    for path in [
        "/spec/finance/main/rdf/finance.ttl",
        "/spec/finance/main/finance.ttl",
        "/spec/finance/v1/finance.ttl",
        "/spec/finance.ttl",
        "/spec/rdf/finance.ttl",
        "/spec/archive/1.0/finance.ttl",
    ] {
        let (status, body) = get(address, path).await?;
        assert_eq!(status, "HTTP/1.1 200 OK", "{path}");
        assert_eq!(body, ontology, "{path}");
    }
    // What only the published pages use is not repeated.
    assert!(!site.join("spec/style.css").exists());
    assert!(!site.join("spec/manifest.yaml").exists());

    // The version cards make way, and everything leads there.
    assert_eq!(texts(&page(&site, "spec-versions"), "main h3"), [
        "main", "v1"
    ]);
    let cards = std::fs::read_to_string(site.join("spec-versions/index.html"))?;
    assert!(
        cards.contains("href=\"../spec/finance/main/index.html\""),
        "{cards}"
    );
    assert!(
        std::fs::read_to_string(&main)?
            .contains("href=\"../../../spec-versions/index.html\""),
        "the specification leads back to the versions"
    );
    assert!(
        std::fs::read_to_string(site.join("index.html"))?
            .contains("href=\"spec-versions/\""),
        "the tab opens the versions"
    );
    Ok(())
}

#[tokio::test]
async fn an_rdf_file_can_be_at_the_root_of_the_website() -> Result<()> {
    let built = built(
        "<urn:test:rdf> ga:routeAlias \"/\" ; ga:contentRevision \
         <urn:test:main> .",
    )
    .await?;
    let site = built.site();
    let read = |file: &str| std::fs::read(site.join(file));
    assert_eq!(
        read("finance.ttl")?,
        read("spec/finance/main/rdf/finance.ttl")?
    );
    Ok(())
}

#[tokio::test]
async fn an_image_keeps_the_name_that_it_states() -> Result<()> {
    const IMAGE: &str = r#"
<urn:test:spec> ga:collector <urn:test:harbour> .
<urn:test:harbour> a ga:CollectorUse ; ga:collectorType ga:ImageCollector ;
    ga:source "model/harbour.svg" ; ga:sourcePath "model/harbour.svg" ;
    ga:asset <urn:test:harbour:image> .
<urn:test:main> ga:routeAlias "/spec/" .
"#;
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 \
               4\"><title>Harbour</title><path d=\"M0 0h4v4z\"/></svg>\n";
    let build = async |name: &str| {
        let (root, source) = repository(&format!(
            "{IMAGE}<urn:test:harbour:image> ga:routeAlias \"{name}\" ."
        ))
        .await?;
        std::fs::write(source.join("model/harbour.svg"), svg)?;
        git(&source, &["add", "."]).await?;
        git(&source, &[
            "commit",
            "-q",
            "-m",
            "draw the harbour",
        ])
        .await?;
        git(&source, &["tag", "-f", "v1"]).await?;
        build_prepared(root, source).await
    };
    let built = build("assets/Harbour.svg").await?;
    for folder in ["spec/finance/main", "spec/finance/v1", "spec"] {
        let file = built.site().join(folder).join("assets/Harbour.svg");
        let published = std::fs::read_to_string(&file)
            .with_context(|| file.display().to_string())?;
        assert_eq!(published, svg);
    }
    for name in ["../harbour.svg", "/harbour.svg", "harbour/"] {
        let error = build(name).await.err().context(name.to_owned())?;
        assert!(
            format!("{error:#}").contains("ga:routeAlias"),
            "{name}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_alias_replaces_nothing() -> Result<()> {
    for (statement, taken) in [
        (
            "<urn:test:main> ga:routeAlias \"/spec/finance/v1/\" .",
            "spec/finance/v1/index.html",
        ),
        (
            "<urn:test:spec:specification> ga:routeAlias \"/earlier/\" .",
            "earlier/index.html",
        ),
        // Both versions have the target.
        (
            "<urn:test:rdf> ga:routeAlias \"/\" .",
            "finance.ttl",
        ),
        (
            "<urn:test:main> ga:routeAlias \"/\" .",
            "home page",
        ),
        (
            "<urn:test:main> ga:routeAlias \"earlier/\" .",
            "starts with a /",
        ),
    ] {
        let error = built(statement)
            .await
            .err()
            .with_context(|| format!("{statement} is refused"))?;
        let message = format!("{error:#}");
        assert!(
            message.contains("ga:routeAlias") && message.contains(taken),
            "{message}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_website_with_aliases_can_be_built_again() -> Result<()> {
    let (root, source) =
        repository("<urn:test:main> ga:routeAlias \"/spec/\" .").await?;
    let output = root.path().join("output");
    let build = async || {
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(&source)
            .arg("--output")
            .arg(&output)
            .output()
            .await?;
        anyhow::ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(())
    };
    build().await?;
    let site = output.join("site");
    assert!(site.join("spec/rdf/finance.ttl").is_file());
    // Without the alias its files go, and the cards are back.
    let definitions = source.join("publication/draft.ttl");
    let declared = std::fs::read_to_string(&definitions)?;
    std::fs::write(
        &definitions,
        declared.replace("<urn:test:main> ga:routeAlias \"/spec/\" .", ""),
    )?;
    git(&source, &["commit", "-q", "-am", "no alias"]).await?;
    build().await?;
    assert!(!site.join("spec/rdf").exists());
    assert!(!site.join("spec-versions").exists());
    assert_eq!(texts(&page(&site, "spec"), "main h3"), [
        "main", "v1"
    ]);
    Ok(())
}

/// Aliases are written after the pages, so the website's links to its own
/// address know them by the plan of the outputs.
#[tokio::test]
async fn links_to_further_addresses_are_no_issues() -> Result<()> {
    let (root, source) = repository(
        "<urn:test:main> ga:routeAlias \"/newest/\" \
         .\n<urn:test:spec:specification> ga:routeAlias \"document/\" \
         .\n<urn:test:rdf> ga:routeAlias \"/\" ; ga:contentRevision \
         <urn:test:main> .",
    )
    .await?;
    let known = [
        "newest/",
        "newest/index.html",
        "newest/document/",
        "newest/rdf/finance.ttl",
        "finance.ttl",
    ];
    let links: String = known
        .iter()
        .chain(&["unknown/", "unknown.ttl"])
        .map(|link| format!("- [to](https://example.org/quay/{link})\n"))
        .collect();
    std::fs::write(
        source.join("README.md"),
        format!("# Finance\n\n{links}"),
    )?;
    let output = root.path().join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["--verbose", "build", "--offline"])
        .args(["--site-url", "https://example.org/quay/"])
        .arg(&source)
        .arg("--output")
        .arg(&output)
        .output()
        .await?;
    let log = String::from_utf8_lossy(&result.stderr);
    anyhow::ensure!(result.status.success(), "{log}");
    for link in known {
        let file = output.join("site").join(link);
        assert!(file.exists(), "{link} is published");
    }
    let report =
        std::fs::read_to_string(output.join("site/quality-issues.html"))?;
    let reported: Vec<_> =
        ["newest/", "finance.ttl", "unknown/", "unknown.ttl"]
            .into_iter()
            .filter(|path| {
                report.contains(&format!(
                    "https://example.org/quay/{path}, which"
                ))
            })
            .collect();
    assert_eq!(reported, ["unknown/", "unknown.ttl"], "{log}");
    Ok(())
}
