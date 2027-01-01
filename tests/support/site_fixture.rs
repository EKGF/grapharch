//! Build a `tests/fixtures/chapters` fixture with `grapharch build` and
//! read the generated pages.
// Several test crates include this module; each uses a subset of it.
#![allow(dead_code)]
mod page_parts;
#[path = "test_ekgids.rs"]
pub mod test_ekgids;

use {
    anyhow::{Result, ensure},
    scraper::{Html, Selector},
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/chapters"
);

pub fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A built fixture: its source tree and output directory.
pub struct Built {
    _root:      tempfile::TempDir,
    pub source: PathBuf,
    pub output: PathBuf,
}

impl Built {
    pub fn site(&self) -> PathBuf { self.output.join("site") }
}

/// The fixture copied into a fresh directory, before building.
pub fn prepare(fixture: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    copy(&Path::new(FIXTURES).join(fixture), &source);
    Ok((root, source))
}

/// Build a prepared source tree. An error of its sources fails the build.
pub async fn build_prepared(
    root: tempfile::TempDir,
    source: PathBuf,
) -> Result<Built> {
    build_with(root, source, &["--strict"]).await
}

/// Build a prepared source tree whose sources have errors, such as a use
/// case without an EKGID: the website is written all the same.
pub async fn build_with_errors(
    root: tempfile::TempDir,
    source: PathBuf,
) -> Result<Built> {
    build_with(root, source, &[]).await
}

async fn build_with(
    root: tempfile::TempDir,
    source: PathBuf,
    policy: &[&str],
) -> Result<Built> {
    test_ekgids::name(&source);
    let output = root.path().join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .args(policy)
        .arg(&source)
        .arg("--output")
        .arg(&output)
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(Built { _root: root, source, output })
}

/// Build a fixture as a user does: `grapharch build --offline --output out .`
/// run inside the repository, with a relative source and output.
pub async fn build_in_place(fixture: &str) -> Result<Built> {
    let (root, source) = prepare(fixture)?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--output", "../output", "."])
        .current_dir(&source)
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = root.path().join("output");
    Ok(Built { _root: root, source, output })
}

/// Copy and build a fixture.
pub async fn build(fixture: &str) -> Result<Built> {
    let (root, source) = prepare(fixture)?;
    build_prepared(root, source).await
}

/// The page at `route`, with the parts that it shares with other pages.
pub fn page(site: &Path, route: &str) -> Html {
    let file = site.join(route).join("index.html");
    let html = std::fs::read_to_string(&file)
        .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    Html::parse_document(&page_parts::whole(&html, site))
}

pub fn texts(html: &Html, selector: &str) -> Vec<String> {
    html.select(&Selector::parse(selector).unwrap())
        .map(|node| node.text().collect::<String>().trim().to_owned())
        .collect()
}

pub fn tabs(html: &Html) -> Vec<String> { texts(html, ".repository-tabs a") }

pub fn current_tab(html: &Html) -> Vec<String> {
    texts(html, ".repository-tabs a[aria-current]")
}

pub fn sidebar(html: &Html) -> String {
    texts(html, ".repository-sidebar-content").join(" ")
}

/// The rows of the first table in `main`: each row's cell texts and its
/// first link.
pub fn table(html: &Html) -> Vec<(Vec<String>, String)> {
    html.select(&Selector::parse("main table tbody tr").unwrap())
        .map(|row| {
            let cells = row
                .select(&Selector::parse("td").unwrap())
                .map(|cell| cell.text().collect::<String>().trim().to_owned())
                .collect();
            let href = row
                .select(&Selector::parse("a").unwrap())
                .next()
                .and_then(|link| link.value().attr("href"))
                .unwrap_or_default()
                .to_owned();
            (cells, href)
        })
        .collect()
}

/// A landing page's overview rows: section, count and link.
pub fn overview(html: &Html) -> Vec<(String, String, String)> {
    table(html)
        .into_iter()
        .map(|(cells, href)| (cells[0].clone(), cells[1].clone(), href))
        .collect()
}

/// The prefixes of the files that [`harbour`] adds.
const PREFIXES: &str =
    "\
@prefix uc: <https://ekgf.org/ontology/use-case#> .
@prefix story: <https://ekgf.org/ontology/story#> \
     .
@prefix data-element: <https://ekgf.org/ontology/data-element#> .
@prefix \
     outcome: <https://ekgf.org/ontology/outcome#> .
@prefix persona: <https://ekgf.org/ontology/persona#> \
     .
@prefix lifecycle: <https://ekgf.org/ontology/lifecycle#> .
@prefix annotation: \
     <https://ekgf.org/ontology/annotation#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> \
     .
@prefix h: <https://harbour.example/id/> .
";

/// The harbour of the use case fixture, with more Turtle `files`.
pub async fn harbour(files: &[(&str, &str)]) -> Result<Built> {
    let (root, source) = harbour_with(files)?;
    build_prepared(root, source).await
}

/// [`harbour`] with things that are blank nodes, which have no EKGID.
pub async fn harbour_of_blank_nodes(files: &[(&str, &str)]) -> Result<Built> {
    let (root, source) = harbour_with(files)?;
    build_with_errors(root, source).await
}

fn harbour_with(
    files: &[(&str, &str)],
) -> Result<(tempfile::TempDir, PathBuf)> {
    let (root, source) = prepare("use-cases")?;
    for (path, text) in files {
        let path = source.join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, format!("{PREFIXES}{text}"))?;
    }
    Ok((root, source))
}
