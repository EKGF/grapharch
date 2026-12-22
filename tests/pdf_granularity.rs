//! A site's ontology PDFs are never one per file: the smallest PDF is one
//! ontology IRI, and the ontologies of a known family are grouped up to their
//! module, then their family, while the group's estimated size stays within
//! the bound. The chosen grouping is recorded as RDF.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::{Context, Result},
    site_fixture::{build_prepared, prepare},
    std::path::Path,
};

const GA: &str = "https://ekgf.org/ontology/grapharch#";

/// The PDF files the site publishes, by file name.
fn pdfs(site: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(site.join("pdf")).context("no pdf/")? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

fn overlay(source: &Path, statements: &str) -> Result<()> {
    std::fs::create_dir_all(source.join(".grapharch"))?;
    std::fs::write(
        source.join(".grapharch/project.ttl"),
        format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
             .\n<urn:example:overlay> a ga:SiteOverlay {statements} .\n"
        ),
    )?;
    Ok(())
}

fn graph(output: &Path) -> Result<String> {
    Ok(std::fs::read_to_string(
        output.join("documentation.nq"),
    )?)
}

#[tokio::test]
async fn a_small_family_publishes_one_pdf() -> Result<()> {
    let (root, source) = prepare("pdf-granularity")?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    let pdfs = pdfs(&site)?;
    // One FIBO PDF for the three FIBO ontologies, one for the harbour
    // ontology, whose two files share one PDF.
    assert_eq!(pdfs, ["fibo.pdf", "harbour.pdf"], "{pdfs:?}");
    // Each FIBO specification links the family PDF.
    let spec = std::fs::read_to_string(
        site.join("spec/fibo-fnd-relations/index.html"),
    )?;
    assert!(
        spec.contains("pdf/fibo.pdf"),
        "the spec links the family PDF"
    );
    let graph = graph(&built.output)?;
    assert!(graph.contains(&format!("<{GA}PdfGroup>")));
    assert!(graph.contains(&format!("<{GA}pdfGroupLevel> <{GA}PerFamily>")));
    assert_eq!(
        graph
            .lines()
            .filter(|line| line.contains(&format!("<{GA}pdfGroupMember>")))
            .count(),
        3,
        "{graph}"
    );
    Ok(())
}

#[tokio::test]
async fn a_family_with_a_member_too_large_to_group_keeps_every_ontology()
-> Result<()> {
    let (root, source) = prepare("pdf-granularity")?;
    // Within the limit as Turtle, but not once every IRI is written out.
    let long = "x".repeat(250);
    let mut agents =
        std::fs::read_to_string(source.join("fibo/fnd/agents.ttl"))?;
    agents.push_str(&format!(
        "@prefix x: <https://example.org/{long}/> .\n"
    ));
    for link in 0..12_000 {
        agents.push_str(&format!("x:a{link} x:next x:b{link} .\n"));
    }
    std::fs::write(source.join("fibo/fnd/agents.ttl"), agents)?;
    // The issue is a warning, so the strict build succeeds.
    let built = build_prepared(root, source).await?;
    let pdfs = pdfs(&built.site())?;
    assert!(!pdfs.contains(&"fibo.pdf".to_owned()), "{pdfs:?}");
    assert_eq!(
        pdfs.len(),
        4,
        "every ontology has a PDF: {pdfs:?}"
    );
    let report =
        std::fs::read_to_string(built.site().join("quality-issues.html"))?;
    assert!(
        report.contains("quality-pdf-group-failed") &&
            report.contains("has more than 8 MiB of N-Triples"),
        "{report}"
    );
    Ok(())
}

#[tokio::test]
async fn a_large_family_publishes_one_pdf_per_module() -> Result<()> {
    let (root, source) = prepare("pdf-granularity")?;
    // The family's six terms exceed the bound; Foundations' four do not.
    overlay(&source, "; ga:pdfTermBound 5")?;
    let built = build_prepared(root, source).await?;
    let pdfs = pdfs(&built.site())?;
    assert!(
        pdfs.contains(&"fibo-fnd.pdf".to_owned()),
        "{pdfs:?}"
    );
    assert!(!pdfs.contains(&"fibo.pdf".to_owned()), "{pdfs:?}");
    // The Business Entities module has one ontology: its own PDF.
    assert!(
        pdfs.iter().any(|name| name.starts_with("fibo-be-")),
        "{pdfs:?}"
    );
    assert_eq!(pdfs.len(), 3, "{pdfs:?}");
    assert!(
        graph(&built.output)?
            .contains(&format!("<{GA}pdfGroupLevel> <{GA}PerModule>"))
    );
    Ok(())
}

#[tokio::test]
async fn per_ontology_granularity_publishes_one_pdf_per_ontology_iri()
-> Result<()> {
    let (root, source) = prepare("pdf-granularity")?;
    overlay(&source, "; ga:pdfGranularity ga:PerOntology")?;
    let built = build_prepared(root, source).await?;
    let pdfs = pdfs(&built.site())?;
    // Four ontology IRIs, five files.
    assert_eq!(pdfs.len(), 4, "{pdfs:?}");
    assert!(
        pdfs.contains(&"harbour.pdf".to_owned()),
        "{pdfs:?}"
    );
    assert!(
        !pdfs.iter().any(|name| name.contains("crane")),
        "{pdfs:?}"
    );
    Ok(())
}

#[tokio::test]
async fn the_pdf_opt_out_publishes_no_grouped_pdf() -> Result<()> {
    let (root, source) = prepare("pdf-granularity")?;
    overlay(&source, "; ga:disableRenderer ga:TypstRenderer")?;
    let built = build_prepared(root, source).await?;
    assert!(
        !built.site().join("pdf").exists() || pdfs(&built.site())?.is_empty()
    );
    Ok(())
}
