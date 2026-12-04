//! A site overlay that disables `ga:TypstRenderer` publishes no PDF: neither
//! the website's companion PDF nor the paired PDF of any specification the
//! build generates for a discovered ontology.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::{Result, ensure},
    site_fixture::{build_prepared, page, prepare},
    std::{
        path::{Path, PathBuf},
        process::Command,
    },
};

const OVERLAY: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                       .\n<urn:example:overlay> a ga:SiteOverlay ;\n    \
                       ga:disableRenderer ga:TypstRenderer .\n";

fn git(source: &Path, args: &[&str]) -> Result<()> {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=Example",
            "-c",
            "user.email=example@example.test",
        ])
        .args(args)
        .current_dir(source)
        .status()?;
    ensure!(status.success(), "git {args:?} failed");
    Ok(())
}

/// The ontologies fixture as a committed repository, with an optional
/// overlay.
async fn built(overlay: Option<&str>) -> Result<site_fixture::Built> {
    let (root, source) = prepare("ontologies")?;
    if let Some(overlay) = overlay {
        std::fs::create_dir_all(source.join(".grapharch"))?;
        std::fs::write(source.join(".grapharch/project.ttl"), overlay)?;
    }
    git(&source, &["init", "--quiet"])?;
    git(&source, &["add", "."])?;
    git(&source, &[
        "commit",
        "--quiet",
        "-m",
        "Add harbour models",
        "--date",
        "2026-05-04T10:00:00Z",
    ])?;
    build_prepared(root, source).await
}

/// Every PDF file beneath `directory`.
fn pdfs(directory: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(pdfs(&path));
        } else if path.extension().is_some_and(|ext| ext == "pdf") {
            found.push(path);
        }
    }
    found
}

fn pdf_links(site: &Path, route: &str) -> usize {
    page(site, route)
        .select(&scraper::Selector::parse("a[href$='.pdf']").unwrap())
        .count()
}

#[tokio::test]
async fn an_overlay_that_disables_the_pdf_renderer_publishes_no_pdf()
-> Result<()> {
    let built = built(Some(OVERLAY)).await?;
    let site = built.site();
    assert_eq!(pdfs(&site), Vec::<PathBuf>::new());
    assert_eq!(
        pdf_links(&site, ""),
        0,
        "no companion PDF download"
    );
    assert_eq!(
        pdf_links(&site, "spec/harbour"),
        0,
        "no specification PDF download"
    );
    Ok(())
}

/// The control: the same build without the overlay publishes the companion
/// PDF and the specifications' PDFs.
#[tokio::test]
async fn without_the_overlay_the_site_and_specifications_publish_pdfs()
-> Result<()> {
    let built = built(None).await?;
    let site = built.site();
    let found = pdfs(&site);
    assert!(
        found.iter().any(|pdf| pdf.parent() == Some(site.as_path())),
        "companion PDF: {found:?}"
    );
    assert!(
        found.iter().any(|pdf| {
            pdf.strip_prefix(&site).is_ok_and(|path| {
                path == std::path::Path::new("pdf/harbour.pdf")
            })
        }),
        "the specification PDF is at pdf/<slug>.pdf: {found:?}"
    );
    let specification =
        std::fs::read_to_string(site.join("spec/harbour/index.html"))?;
    assert!(
        specification.contains("href=\"../../pdf/harbour.pdf\""),
        "the specification links its PDF: {specification}"
    );
    assert!(pdf_links(&site, "") > 0);
    Ok(())
}
