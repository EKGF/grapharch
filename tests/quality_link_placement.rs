//! A site with quality issues links each chapter's report once, as the
//! last item of that chapter's sidebar; no footer and no page links the
//! complete report.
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

/// How often `html` links the complete report, and how often its
/// Documentation report: (inside the sidebar, elsewhere).
fn placements(html: &str) -> (usize, (usize, usize)) {
    let complete = html.matches("quality-issues.html\"").count();
    let aside = html.find("<aside").unwrap_or(html.len());
    let end = html[aside..]
        .find("</aside>")
        .map_or(aside, |at| aside + at);
    let chapter = html
        .match_indices("quality-issues-documentation.html\"")
        .map(|(at, _)| at)
        .fold((0, 0), |(inside, outside), at| {
            if at > aside && at < end {
                (inside + 1, outside)
            } else {
                (inside, outside + 1)
            }
        });
    (complete, chapter)
}

fn assert_placement(site: &Path, chapter: &str) -> Result<()> {
    let page = std::fs::read_to_string(site.join(chapter))?;
    assert_eq!(
        placements(&page),
        (0, (1, 0)),
        "a page links its chapter's report once, in its sidebar, and never \
         the complete report"
    );
    // The item is the sidebar's last.
    let item = page.find("class=\"chapter-quality\"").unwrap();
    let rest = &page[item..page[item..].find("</aside>").unwrap() + item];
    assert!(!rest.contains("<li><a") || rest.matches("<li><a").count() == 1);
    let home = std::fs::read_to_string(site.join("index.html"))?;
    assert_eq!(
        placements(&home).0,
        0,
        "the home page links no complete report"
    );
    assert!(
        !home.contains("<footer") ||
            !home[home.find("<footer").unwrap()..]
                .contains("quality-issues")
    );
    assert!(site.join("quality-issues.html").is_file());
    assert!(site.join("quality-issues-documentation.html").is_file());
    Ok(())
}

#[tokio::test]
async fn a_configured_site_links_its_chapter_report_in_the_sidebar()
-> Result<()> {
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
        .arg("--offline")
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
async fn a_repository_site_links_its_chapter_report_in_the_sidebar()
-> Result<()> {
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
