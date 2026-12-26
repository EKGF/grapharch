//! A built website publishes each ontology's original file, byte for byte,
//! and its other RDF and OWL 2 serializations beside the ontology's page,
//! links them as downloads and announces them as alternates.
use {
    anyhow::Result,
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const FIXTURES: &str = "tests/fixtures/ontology-formats";

const EXTENSIONS: [&str; 10] = [
    "ttl", "owl", "rdf", "nt", "jsonld", "ofn", "omn", "owx", "owj", "owjl",
];

/// Build a website of one fixture and return the ontology page's directory.
async fn build(file: &str, root: &Path) -> Result<PathBuf> {
    let original = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURES)
        .join(file);
    tokio::fs::copy(&original, root.join(file)).await?;
    build_site(root).await
}

/// Build the website of the sources in `root`.
async fn build_site(root: &Path) -> Result<PathBuf> {
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .current_dir(root)
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(root.join(".grapharch/output/site"))
}

/// The directory of the page linking the original.
async fn page(site: &Path, file: &str) -> Result<(PathBuf, String)> {
    let mut pending = vec![site.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let mut entries = tokio::fs::read_dir(&directory).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if entry.file_type().await?.is_dir() {
                pending.push(path);
            } else if path.file_name().is_some_and(|name| name == "index.html")
            {
                let html = tokio::fs::read_to_string(&path).await?;
                if html.contains(&format!("href=\"{file}\"")) &&
                    html.contains("ontology-downloads")
                {
                    return Ok((directory, html));
                }
            }
        }
    }
    anyhow::bail!("no page links {file}")
}

async fn assert_published(file: &str) -> Result<()> {
    let root = tempfile::tempdir()?;
    let site = build(file, root.path()).await?;
    let (directory, html) = page(&site, file).await?;
    let original = tokio::fs::read(root.path().join(file)).await?;
    assert_eq!(
        tokio::fs::read(directory.join(file)).await?,
        original
    );
    for extension in EXTENSIONS {
        let name = format!("pizza.{extension}");
        let bytes = tokio::fs::read(directory.join(&name)).await?;
        assert!(!bytes.is_empty(), "{name} is empty");
        assert!(
            html.contains(&format!("href=\"{name}\"")),
            "{name} is not linked"
        );
        assert!(
            html.contains("<link rel=\"alternate\" type=\"") &&
                html.contains(&format!("href=\"{name}\" title=")),
            "{name} is not announced"
        );
    }
    assert!(html.contains("type=\"text/turtle\" download"));
    assert!(html.contains("type=\"application/owl+xml\" download"));
    assert!(html.contains("type=\"application/owl+json\" download"));
    assert!(html.contains("type=\"application/owl+jsonl\" download"));
    // A source without named graphs has no N-Quads serialization.
    assert!(!directory.join("pizza.nq").exists());
    Ok(())
}

#[tokio::test]
async fn turtle_ontology_page_publishes_every_serialization() -> Result<()> {
    assert_published("pizza.ttl").await
}

#[tokio::test]
async fn functional_ontology_page_publishes_every_serialization() -> Result<()>
{
    assert_published("pizza.ofn").await
}

#[tokio::test]
async fn owl_xml_ontology_page_publishes_every_serialization() -> Result<()> {
    assert_published("pizza.owx").await
}

#[tokio::test]
async fn an_ontology_larger_than_one_contribution_chunk_is_published()
-> Result<()> {
    let root = tempfile::tempdir()?;
    let mut original = tokio::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(FIXTURES)
            .join("pizza.ttl"),
    )
    .await?;
    let line = "# Größe: \"a comment that only makes the file long\"\n";
    original.push_str(&line.repeat((3 << 20) / line.len()));
    tokio::fs::write(root.path().join("pizza.ttl"), &original).await?;
    let site = build_site(root.path()).await?;
    let (directory, _) = page(&site, "pizza.ttl").await?;
    assert_eq!(
        tokio::fs::read_to_string(directory.join("pizza.ttl")).await?,
        original
    );
    Ok(())
}

#[tokio::test]
async fn owl_json_ontology_page_publishes_every_serialization() -> Result<()> {
    assert_published("pizza.owj").await?;
    assert_published("pizza.owjl").await
}
