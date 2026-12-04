//! A site with quality issues links its report exactly once on a chapter
//! page, inside the footer, and not at all on the home page.
use {anyhow::Result, std::path::Path, tokio::process::Command};

const DEFINITIONS: &str = r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix dct:<http://purl.org/dc/terms/> .
<urn:quality:project> a ga:Project ; dct:title "Quality" ; ga:scope <urn:quality:scope> ; ga:target <urn:quality:site> .
<urn:quality:scope> a ga:Scope .
<urn:quality:profile> a ga:Profile .
<urn:quality:site> a ga:Target ; dct:title "Quality" ; ga:scope <urn:quality:scope> ; ga:profile <urn:quality:profile> ; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer> ; ga:destination "site" .
"#;

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// Where the report is linked in `html`: (inside the footer, elsewhere).
fn placements(html: &str) -> (usize, usize) {
    let footer = html.find("<footer").unwrap_or(html.len());
    let links = html
        .match_indices("quality-issues.html\"")
        .map(|(at, _)| at);
    links.fold((0, 0), |(inside, outside), at| {
        if at > footer {
            (inside + 1, outside)
        } else {
            (inside, outside + 1)
        }
    })
}

fn assert_placement(site: &Path, chapter: &str) -> Result<()> {
    let home = std::fs::read_to_string(site.join("index.html"))?;
    assert_eq!(
        placements(&home),
        (0, 0),
        "the home page links no report"
    );
    let chapter = std::fs::read_to_string(site.join(chapter))?;
    assert_eq!(
        placements(&chapter),
        (1, 0),
        "a chapter links the report once, in its footer"
    );
    assert!(site.join("quality-issues.html").is_file());
    Ok(())
}

#[tokio::test]
async fn a_configured_site_links_its_report_once_in_the_footer() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(root.path(), "project.ttl", DEFINITIONS);
    write(
        root.path(),
        "docs/index.md",
        "---\ntitle: Home\npermalink: /\n---\n# Home\n\nRead \
         [missing](missing.md).\n",
    );
    write(
        root.path(),
        "docs/guide.md",
        "---\ntitle: Guide\npermalink: /guide/\n---\n# Guide\n\nRead \
         [gone](gone.md).\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "build-site", "--source"])
        .arg(root.path().join("docs"))
        .arg("--definitions")
        .arg(root.path().join("project.ttl"))
        .args([
            "--project",
            "urn:quality:project",
            "--target",
            "urn:quality:site",
        ])
        .arg("--output-root")
        .arg(root.path().join("out"))
        .output()
        .await?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_placement(&root.path().join("out/site"), "guide/index.html")
}

#[tokio::test]
async fn a_repository_site_links_its_report_once_in_the_footer() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(
        root.path(),
        "src/README.md",
        "# Home\n\nSee the [guide](docs/guide.md).\n",
    );
    write(
        root.path(),
        "src/docs/guide.md",
        "# Guide\n\nRead [gone](gone.md).\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(root.path().join("src"))
        .arg("--output")
        .arg(root.path().join("out"))
        .arg("--offline")
        .output()
        .await?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_placement(
        &root.path().join("out/site"),
        "docs/guide/index.html",
    )
}
