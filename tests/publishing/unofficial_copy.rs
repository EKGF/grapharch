//! A project that publishes an unofficial copy says so in every document it
//! publishes, and links to the official work.
use {
    anyhow::Result,
    grapharch::{
        app::showcases,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::pdf_name::Edition,
    std::path::Path,
};

const PREFIXES: &str = "@prefix artgov: \
                        <https://ekgf.org/ontology/artifact-governance#> \
                        .\n@prefix rdfs: \
                        <http://www.w3.org/2000/01/rdf-schema#> .\n";
const MAKER: &str = "ex:project ga:publisher ex:forum .\nex:forum a \
                     artgov:Authority ; rdfs:label \"Harbour Forum\"@en ; \
                     artgov:authorityAcronym \"HF\" .\n";
const COPY: &str =
    "ex:project ga:unofficialCopyOf <https://www.example.org/spec/Tides/> .\n";
const TITLE: &str =
    "<https://www.example.org/spec/Tides/> dct:title \"Tides\"@en .\n";
const OFFICIAL: &str = "<https://www.example.org/spec/Tides/> dct:publisher \
                        ex:standards .\nex:standards a artgov:Authority ; \
                        rdfs:label \"Harbour Standards Group\"@en ; \
                        artgov:authorityAcronym \"HSG\" .\n";

/// Publish the example specification with `statements` about its project.
async fn publish(statements: &[&str], output: &Path) -> Result<PublishOutcome> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    let definitions = format!(
        "{}{PREFIXES}{}",
        include_str!("../../examples/specification/project.ttl"),
        statements.concat()
    );
    async_fs_io::write_bytes(&path, definitions.as_ref()).await?;
    let (dataset, plans) = showcases::specification(&path).await?;
    Publisher::new(dataset)
        .with_edition(Edition::Default)
        .render(&plans[0], output)
        .await
}

#[tokio::test]
async fn a_specification_and_its_pdf_say_that_they_are_a_copy() -> Result<()> {
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) =
        publish(&[MAKER, COPY, TITLE, OFFICIAL], output.path()).await?
    else {
        panic!("publication required")
    };
    let html = std::fs::read_to_string(
        output.path().join("specification/index.html"),
    )?;
    let page = scraper::Html::parse_document(&html);
    let banner = scraper::Selector::parse("main .unofficial-copy p").unwrap();
    let text: Vec<String> = page
        .select(&banner)
        .map(|element| element.text().collect())
        .collect();
    assert_eq!(text, ["Convenience copy of Tides, made by HF. \
                       Official version: \
                       example.org/spec/Tides, published by \
                       Harbour Standards Group (HSG)."]);
    let typst = std::fs::read_to_string(publication.typst_source())?;
    assert!(
        typst.contains(
            "#let ga-unofficial-copy = \"Convenience copy of Tides, made by \
             HF."
        ),
        "every page after the first"
    );
    assert!(
        typst.contains("#link(\"https://www.example.org/spec/Tides/\")"),
        "the first page"
    );
    Ok(())
}

#[tokio::test]
async fn an_original_has_no_banner() -> Result<()> {
    let output = tempfile::tempdir()?;
    publish(&[MAKER], output.path()).await?;
    let html = std::fs::read_to_string(
        output.path().join("specification/index.html"),
    )?;
    assert!(!html.contains("unofficial-copy"), "{html}");
    Ok(())
}

#[tokio::test]
async fn an_incomplete_copy_names_what_is_missing() -> Result<()> {
    for (statements, missing) in [
        (
            [COPY, TITLE, OFFICIAL],
            "must state who made the copy with ga:publisher",
        ),
        ([MAKER, COPY, OFFICIAL], "needs a dct:title"),
        ([MAKER, COPY, TITLE], "needs a dct:publisher"),
    ] {
        let output = tempfile::tempdir()?;
        let Err(error) = publish(&statements, output.path()).await else {
            panic!("{missing}: must be refused")
        };
        let error = format!("{error:#}");
        assert!(error.contains(missing), "{error}");
    }
    Ok(())
}
