//! What each kind of target publishes, from the facts in the graph alone.
use {
    super::*,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        file_identity::testing::graph_writer,
        placed_address::PlacedAddress,
    },
};

const PREFIXES: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix \
                        pub: <https://ekgf.org/ontology/artifact-publication#\
                        > .
<urn:p> a ga:Project ; ga:target <urn:t> .
<urn:publisher> ga:slug \"ekgf\" .
<urn:profile> a ga:Profile .
";
const DOCUMENT: &str = "ga:profile <urn:profile> ; ga:publisher \
                        <urn:publisher> ; ga:slug \"core\" ; ga:documentType \
                        ga:SpecificationDocument";

/// The outputs of `<urn:t>`, published in `site/`, as `kind path` with `*`
/// for an inferred one.
async fn outputs(facts: &str) -> Result<Vec<String>> {
    let directory = tempfile::tempdir()?;
    let file = directory.path().join("facts.ttl");
    async_fs_io::write_bytes(&file, format!("{PREFIXES}{facts}").as_bytes())
        .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 4 * 1024 * 1024)?;
    RdfFile::new("urn:p", "urn:collector", file)?
        .collect(&writer)
        .await?;
    drop(writer);
    worker.await??;
    let target = PublishedTarget {
        view:      RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for("urn:p").await?,
        ),
        project:   NamedNode::new("urn:p")?,
        target:    NamedNode::new("urn:t")?,
        directory: OutputAddress::directory("site")?,
        pdf:       None,
        aliases:   Vec::new(),
        inferred:  false,
    };
    let mut found: Vec<_> = target
        .outputs(&Edition::parse("pr-1")?)
        .await?
        .into_iter()
        .map(|output| {
            let kind = output.kind.iri().into_string();
            format!(
                "{}{} {}{}",
                if output.is_inferred() { "*" } else { "" },
                kind.rsplit('#').next().unwrap_or_default(),
                output.wanted,
                if output.wanted == output.published {
                    String::new()
                } else {
                    format!(" at {}", output.published)
                }
            )
        })
        .collect();
    found.sort();
    Ok(found)
}

/// A website whose PDF has the route `guide.pdf`, with more `facts`.
fn website(facts: &str) -> Result<String> {
    Ok(format!(
        "<urn:t> ga:renderer ga:WebsiteRenderer ; ga:profile <urn:profile> \
         .\n{} ga:route \"guide.pdf\" .\n{facts}",
        PlacedAddress::website_pdf(&NamedNode::new("urn:t")?)
    ))
}

const READY: &str = "<urn:page:a> ga:specificationReady <urn:a> ; \
                     ga:specificationRoute \"spec/a/\" .\n<urn:page:b> \
                     ga:specificationReady <urn:b> ; ga:specificationRoute \
                     \"spec/b/\" .\n";

#[tokio::test]
async fn a_website_has_a_pdf() -> Result<()> {
    assert_eq!(outputs(&website("")?).await?, [
        "*PdfOutput site/guide.pdf",
        "WebsiteOutput site/",
    ]);
    Ok(())
}

#[tokio::test]
async fn a_pdf_that_moved_is_published_at_its_new_route() -> Result<()> {
    let moved = format!(
        "{} ga:movedRoute \"guide-2.pdf\" .",
        PlacedAddress::website_pdf(&NamedNode::new("urn:t")?)
    );
    assert_eq!(outputs(&website(&moved)?).await?, [
        "*PdfOutput site/guide.pdf at site/guide-2.pdf",
        "WebsiteOutput site/",
    ]);
    Ok(())
}

#[tokio::test]
async fn a_ready_ontology_has_a_specification_and_a_pdf() -> Result<()> {
    assert_eq!(outputs(&website(READY)?).await?, [
        "*PdfOutput site/guide.pdf",
        "*PdfOutput site/pdf/a.pdf",
        "*PdfOutput site/pdf/b.pdf",
        "*SpecificationOutput site/spec/a/",
        "*SpecificationOutput site/spec/b/",
        "WebsiteOutput site/",
    ]);
    Ok(())
}

#[tokio::test]
async fn an_ontology_that_is_not_ready_has_no_output() -> Result<()> {
    let facts = "<urn:page:a> ga:specificationGap \"no-date\" .\n<urn:page:b> \
                 ga:specificationRoute \"spec/b/\" .";
    assert_eq!(outputs(&website(facts)?).await?.len(), 2);
    Ok(())
}

#[tokio::test]
async fn a_group_replaces_the_pdfs_of_its_members() -> Result<()> {
    let grouped = format!(
        "{READY}<urn:group> a ga:PdfGroup ; ga:route \"pdf/family.pdf\" ; \
         ga:pdfGroupOf <urn:family> ; ga:pdfGroupMember <urn:a> ."
    );
    assert_eq!(outputs(&website(&grouped)?).await?, [
        "*PdfOutput site/guide.pdf",
        "*PdfOutput site/pdf/b.pdf",
        "*PdfOutput site/pdf/family.pdf",
        "*SpecificationOutput site/spec/a/",
        "*SpecificationOutput site/spec/b/",
        "WebsiteOutput site/",
    ]);
    Ok(())
}

#[tokio::test]
async fn a_profile_without_pdfs_plans_none() -> Result<()> {
    let facts =
        format!("{READY}<urn:profile> ga:disableRenderer ga:TypstRenderer .");
    assert_eq!(outputs(&website(&facts)?).await?, [
        "*SpecificationOutput site/spec/a/",
        "*SpecificationOutput site/spec/b/",
        "WebsiteOutput site/",
    ]);
    Ok(())
}

#[tokio::test]
async fn a_specification_has_a_pdf_named_by_its_edition() -> Result<()> {
    let target =
        format!("<urn:t> ga:renderer ga:SpecificationRenderer ; {DOCUMENT}");
    assert_eq!(outputs(&format!("{target} .")).await?, [
        "*PdfOutput site/ekgf-spec-core-pr-1.pdf",
        "SpecificationOutput site/",
    ]);
    assert_eq!(
        outputs(&format!("{target} ; ga:pairedPdf false .")).await?,
        ["SpecificationOutput site/"]
    );
    Ok(())
}

#[tokio::test]
async fn a_target_that_publishes_a_family_is_a_family_output() -> Result<()> {
    for renderer in ["SpecificationPagesRenderer", "BookshelfRenderer"] {
        assert_eq!(
            outputs(&format!(
                "<urn:t> ga:renderer ga:{renderer} ; {DOCUMENT} \
                 .\n<urn:profile> pub:publishesFamily <urn:family> ."
            ))
            .await?,
            ["FamilyOutput site/"]
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_pdf_target_is_one_declared_file() -> Result<()> {
    assert_eq!(
        outputs(&format!(
            "<urn:t> ga:renderer ga:TypstRenderer ; {DOCUMENT} ."
        ))
        .await?,
        ["PdfOutput site/ekgf-spec-core-pr-1.pdf"]
    );
    Ok(())
}

#[tokio::test]
async fn a_pdf_target_whose_profile_disables_pdfs_is_explained() -> Result<()> {
    let error = outputs(&format!(
        "<urn:t> ga:renderer ga:BookshelfRenderer ; {DOCUMENT} \
         .\n<urn:profile> ga:disableRenderer ga:TypstRenderer ."
    ))
    .await
    .expect_err("a bookshelf publishes PDFs");
    assert_eq!(
        error.to_string(),
        "<urn:t> publishes PDFs, but its profile <urn:profile> disables \
         ga:TypstRenderer; remove the target or the ga:disableRenderer \
         statement"
    );
    Ok(())
}

#[tokio::test]
async fn paired_pdf_messages_have_single_spaces() -> Result<()> {
    for (renderer, value, message) in [
        (
            "BookshelfRenderer",
            "true",
            "<urn:t> ga:pairedPdf applies only to specification, website and \
             Typst renderer targets",
        ),
        (
            "SpecificationRenderer",
            "\"no\"",
            "<urn:t> ga:pairedPdf requires an xsd:boolean literal",
        ),
    ] {
        let error = outputs(&format!(
            "<urn:t> ga:renderer ga:{renderer} ; {DOCUMENT} ; ga:pairedPdf \
             {value} ."
        ))
        .await
        .expect_err(message);
        assert_eq!(error.to_string(), message);
    }
    Ok(())
}
