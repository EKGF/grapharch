//! A zero-configuration website groups its pages into the primary sections
//! Documentation, Code, Data and Repository, in that order. A section is
//! classified by RDF facts on its pages, never by route; each section with
//! content has a header tab, a landing page and its own sidebar, and a section
//! without content is omitted.
use {
    anyhow::{Result, ensure},
    scraper::{Html, Selector},
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/site-sections"
);

fn copy(from: &Path, to: &Path) {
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

/// Builds a fixture in a fresh directory and returns its website directory.
async fn build(fixture: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    copy(&Path::new(FIXTURES).join(fixture), &source);
    let output = root.path().join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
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
    Ok((root, output.join("site")))
}

fn page(site: &Path, route: &str) -> Html {
    let file = site.join(route).join("index.html");
    Html::parse_document(
        &std::fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("{}: {error}", file.display())),
    )
}

fn texts(html: &Html, selector: &str) -> Vec<String> {
    html.select(&Selector::parse(selector).unwrap())
        .map(|node| node.text().collect::<String>().trim().to_owned())
        .collect()
}

fn tabs(html: &Html) -> Vec<String> { texts(html, ".repository-tabs a") }

fn current_tab(html: &Html) -> Vec<String> {
    texts(html, ".repository-tabs a[aria-current]")
}

fn sidebar(html: &Html) -> String {
    texts(html, ".repository-sidebar nav").join(" ")
}

/// The landing page's overview rows: each links a subsection and counts its
/// entries.
fn overview(html: &Html) -> Vec<(String, String, String)> {
    html.select(&Selector::parse("main table tbody tr").unwrap())
        .map(|row| {
            let cells: Vec<_> = row
                .select(&Selector::parse("td").unwrap())
                .map(|cell| cell.text().collect::<String>().trim().to_owned())
                .collect();
            let href = row
                .select(&Selector::parse("a").unwrap())
                .next()
                .and_then(|link| link.value().attr("href"))
                .unwrap_or_default()
                .to_owned();
            (cells[0].clone(), cells[1].clone(), href)
        })
        .collect()
}

#[tokio::test]
async fn code_and_data_show_all_four_sections_in_order() -> Result<()> {
    let (_root, site) = build("code-and-data").await?;
    let home = page(&site, "");
    assert_eq!(tabs(&home), [
        "Documentation",
        "Code",
        "Data",
        "Repository"
    ]);
    assert_eq!(current_tab(&home), ["Documentation"]);
    let guide = page(&site, "docs/guide");
    assert_eq!(current_tab(&guide), ["Documentation"]);
    let guides = sidebar(&guide);
    assert!(guides.contains("Guide"), "{guides}");
    for foreign in ["Modules", "Data Elements", "Berth number"] {
        assert!(
            !guides.contains(foreign),
            "documentation sidebar lists {foreign}: {guides}"
        );
    }

    let code = page(&site, "code");
    assert_eq!(current_tab(&code), ["Code"]);
    assert_eq!(texts(&code, "main h1"), ["Code"]);
    let rows = overview(&code);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "Modules");
    assert_eq!(rows[0].1, "2");
    assert!(rows[0].2.ends_with("code/modules/"), "{rows:?}");
    let modules = page(&site, "code/modules");
    assert_eq!(current_tab(&modules), ["Code"]);
    let code_sidebar = sidebar(&modules);
    assert!(code_sidebar.contains("Modules"), "{code_sidebar}");
    assert!(!code_sidebar.contains("Guide"), "{code_sidebar}");

    let data = page(&site, "data");
    assert_eq!(current_tab(&data), ["Data"]);
    assert_eq!(texts(&data, "main h1"), ["Data"]);
    let rows = overview(&data);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "Data Elements");
    assert_eq!(rows[0].1, "1");
    assert!(rows[0].2.ends_with("data/elements/"), "{rows:?}");
    let elements = page(&site, "data/elements");
    assert_eq!(current_tab(&elements), ["Data"]);
    let data_sidebar = sidebar(&elements);
    assert!(
        data_sidebar.contains("Data Elements"),
        "{data_sidebar}"
    );
    assert!(
        data_sidebar.contains("Berth number"),
        "{data_sidebar}"
    );
    assert!(
        !data_sidebar.contains("Modules"),
        "{data_sidebar}"
    );

    let repository = page(&site, "repository");
    assert_eq!(current_tab(&repository), ["Repository"]);
    let topics: Vec<_> =
        overview(&repository).into_iter().map(|row| row.0).collect();
    assert!(
        topics.contains(&"Releases".to_owned()),
        "{topics:?}"
    );
    assert!(
        topics.contains(&"Licensing & copyright".to_owned()),
        "{topics:?}"
    );
    assert!(
        texts(&home, ".repository-tabs a")
            .iter()
            .zip(home.select(&Selector::parse(".repository-tabs a").unwrap()))
            .all(|(label, link)| {
                let href = link.value().attr("href").unwrap();
                match label.as_str() {
                    "Documentation" => href.is_empty(),
                    "Code" => href == "code/",
                    "Data" => href == "data/",
                    _ => href == "repository/",
                }
            }),
        "section tabs must lead to their landing pages"
    );
    Ok(())
}

#[tokio::test]
async fn a_documentation_only_repository_omits_empty_sections() -> Result<()> {
    let (_root, site) = build("docs-only").await?;
    let home = page(&site, "");
    assert_eq!(tabs(&home), ["Documentation", "Repository"]);
    for empty in ["code", "data"] {
        assert!(
            !site.join(empty).exists(),
            "an empty {empty} section was published"
        );
    }
    Ok(())
}
