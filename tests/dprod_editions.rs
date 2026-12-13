use grapharch::publication::renderers::registry::typst_source;
#[path = "support/definitions.rs"]
mod definitions;
#[path = "support/family_repository.rs"]
mod family_repository;
#[path = "support/revision_fixture.rs"]
mod revision_fixture;

use {
    anyhow::Result,
    grapharch::publication::{
        app::{revision_build::TargetSelection, showcases},
        collectors::rdf::RdfFile,
        core::{Collector, collect_all, dataset::Dataset, writer::GraphWriter},
        planner::{assembly::Assembler, plan::TargetPlanner},
        renderers::registry::Publisher,
    },
    oxrdf::NamedNode,
    std::{path::Path, sync::Arc},
};

#[tokio::test]
async fn declared_edition_targets_render_from_one_restored_source_revision()
-> Result<()> {
    let output = tempfile::tempdir()?;
    render_dual_editions(output.path(), false).await
}

#[tokio::test]
#[ignore = "retained PDF visual acceptance artifacts"]
async fn review_dual_edition_pdfs() -> Result<()> {
    render_dual_editions(Path::new("output/pdf/dprod-editions"), false).await
}

#[tokio::test]
async fn omg_cover_metadata_can_continue_without_a_numbered_footer()
-> Result<()> {
    let output = tempfile::tempdir()?;
    render_dual_editions(output.path(), true).await
}

async fn render_dual_editions(
    output: &Path,
    long_metadata: bool,
) -> Result<()> {
    let mut fixture =
        revision_fixture::RevisionFixture::new(Path::new("examples/dprod"))?;
    let mut ttl = definitions::set_property(
        &std::fs::read_to_string(fixture.definitions())?,
        "urn:dprod-showcase:pdf",
        "https://ekgf.org/ontology/grapharch#destination",
        definitions::literal("pdf"),
    )?;
    ttl.push_str(include_str!("fixtures/submission-theme.ttl"));
    ttl.push_str(
        r##"
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
ex:project ga:target ex:submission .
ex:pdf ga:publicationStatus "Community Draft" .
ex:submission a ga:Target ; dct:title "DPROD OMG submission preview" ;
    ga:subtitle "Prepared for review; not an approved OMG specification" ;
    ga:scope ex:scope ; ga:profile ex:submission-profile ; ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SubmissionDocument> ; <https://ekgf.org/ontology/grapharch#slug> "dprod" ;
    ga:destination "pdf" ; ga:publisher ex:omg-authority ;
    ga:publicationStatus "Submission Preview" ;
    ga:publicationDate "2026-10-24"^^<http://www.w3.org/2001/XMLSchema#date> ;
    ga:latestVersion <https://example.org/dprod/> .
ex:submission-profile a ga:Profile ; ga:theme <urn:example:submission-theme:theme> ;
    ga:placement <urn:dprod-showcase:pdf-placement:abstract>,
        <urn:dprod-showcase:pdf-placement:overview>,
        <urn:dprod-showcase:pdf-placement:classes>,
        <urn:dprod-showcase:pdf-placement:example> .
ex:omg-authority a <https://ekgf.org/ontology/artifact-governance#Authority> ; <https://ekgf.org/ontology/grapharch#slug> "omg" ;
    rdfs:label "Object Management Group submission preview" ;
    <https://ekgf.org/ontology/artifact-governance#authorityAcronym> "OMG" ;
    ga:accentColor "#004c6d" ; ga:url "https://www.omg.org/" .
"##,
    );
    if long_metadata {
        ttl = ttl.replace(
            "DPROD OMG submission preview",
            &format!(
                "DPROD OMG submission preview {}",
                "A long explicitly supplied publication title. ".repeat(80)
            ),
        );
    }
    fixture.edit_definitions(|_| Ok(ttl))?;
    let (dataset, plans) = fixture.collect(TargetSelection::All).await?;
    assert_eq!(
        plans.len(),
        4,
        "every declared active target must be resolved"
    );
    let saved = tempfile::tempdir()?;
    let archive = saved.path().join("source.nq");
    dataset.export(archive.clone()).await?;
    fixture.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let publications = showcases::publish(
        &Publisher::new(restored).with_edition(
            grapharch::publication::core::pdf_name::Edition::Default,
        ),
        &plans,
        output,
    )
    .await?;
    assert_eq!(publications.len(), 4);
    let revisions: std::collections::HashSet<_> = publications
        .iter()
        .map(|p| p.manifest.input_revision.as_str())
        .collect();
    assert_eq!(revisions.len(), 1);
    let community = tokio::fs::read_to_string(
        typst_source(output, &output.join("pdf/ekgf-spec-dprod.pdf")).await?,
    )
    .await?;
    let submission = tokio::fs::read_to_string(
        typst_source(
            output,
            &output.join("pdf/omg-submission-dprod.pdf"),
        )
        .await?,
    )
    .await?;
    for body in [&community, &submission] {
        assert!(body.contains("managed, and governed collection of data"));
        assert!(body.contains("Document provenance"));
    }
    assert!(community.contains("Community Draft"));
    assert!(!community.contains("DPROD OMG submission preview"));
    assert!(submission.contains("DPROD OMG submission preview"));
    assert!(submission.contains("Submission Preview"));
    assert!(
        submission.contains("  body_font: \"Liberation Serif\",") &&
            submission.contains("  body_size: 10pt,"),
        "the submission theme selects Times-compatible 10pt typography"
    );
    let pdf =
        tokio::fs::read(output.join("pdf/omg-submission-dprod.pdf")).await?;
    assert!(
        String::from_utf8_lossy(&pdf).contains("LiberationSerif"),
        "the portable Times-compatible font must be embedded"
    );

    assert!(
        submission.contains("// Theme: urn:example:submission-theme:theme")
    );
    assert!(
        community.contains(
            "// Theme: https://ekgf.org/ontology/grapharch#ReaderTheme"
        )
    );
    assert!(submission.contains("#set page(numbering: \"i\")"));
    assert!(submission.contains("#set page(numbering: \"1\")"));
    assert!(submission.contains("not an approved OMG specification"));
    for relative in ["pdf/ekgf-spec-dprod.pdf", "pdf/omg-submission-dprod.pdf"]
    {
        assert!(
            tokio::fs::read(output.join(relative))
                .await?
                .starts_with(b"%PDF-")
        );
    }
    Ok(())
}

/// Authored links between sibling targets stay relative to the published page.
/// The same output then works in production, the showcase gallery, previews
/// and local builds; `ga:thisVersion` is canonical identity, never a link base.
#[tokio::test]
async fn edition_links_resolve_to_sibling_pdfs_in_the_build_output()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    let fixture = format!(
        r##"{}
ex:project ga:target ex:ekgf-edition, ex:omg-edition .
ex:ekgf-edition a ga:Target ; dct:title "Community edition" ;
    ga:scope ex:scope ; ga:profile ex:profile ;
    ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "specification" ; <https://ekgf.org/ontology/grapharch#publisher> <urn:uuid:6c1408aa-039c-42f9-8dee-9c3f0009d61a> ;
    ga:destination "pdf" .
ex:omg-edition a ga:Target ; dct:title "Submission-preview edition" ;
    ga:scope ex:scope ; ga:profile ex:profile ;
    ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SubmissionDocument> ; <https://ekgf.org/ontology/grapharch#slug> "specification" ; <https://ekgf.org/ontology/grapharch#publisher> <urn:uuid:6c1408aa-039c-42f9-8dee-9c3f0009d61a> ;
    ga:destination "pdf" .
ex:target ga:metadataRow ex:version-link, ex:latest-link, ex:edition-links .
ex:version-link a ga:MetadataRow ; ga:order 1 ; ga:field "thisVersion" ; dct:title "This version:" .
ex:latest-link a ga:MetadataRow ; ga:order 2 ; ga:field "latestVersion" ; dct:title "Latest version:" .
ex:edition-links a ga:MetadataRow ; ga:order 3 ; ga:field "custom" ;
    dct:title "PDF editions:" ; ga:body """<a href="../pdf/ekgf-spec-specification.pdf">EKGF community PDF</a><br><a href="../pdf/ekgf-submission-specification.pdf">OMG submission-preview PDF</a>""" .
"##,
        include_str!("../examples/specification/project.ttl")
    );
    async_fs_io::write_bytes(&path, (fixture).as_ref()).await?;
    let project = "urn:specification:project";
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
    collect_all(
        vec![Arc::new(RdfFile::new(
            project,
            "urn:specification:collector",
            path,
        )?) as Arc<dyn Collector>],
        &writer,
        1,
    )
    .await?;
    let revision = Assembler::new(dataset.clone()).assemble(project).await?;
    let planner = TargetPlanner::new(dataset.clone(), revision);
    let mut plans = Vec::new();
    for target in ["target", "ekgf-edition", "omg-edition"] {
        plans.push(
            planner
                .resolve(
                    project,
                    &NamedNode::new(format!("urn:specification:{target}"))?,
                    &writer,
                )
                .await?,
        );
    }
    drop(writer);
    worker.await??;
    source.close()?;
    let output = tempfile::tempdir()?;
    showcases::publish(
        &Publisher::new(dataset).with_edition(
            grapharch::publication::core::pdf_name::Edition::Default,
        ),
        &plans,
        output.path(),
    )
    .await?;
    let page = output.path().join("specification/index.html");
    let html = tokio::fs::read_to_string(&page).await?;
    let document = scraper::Html::parse_document(&html);
    let download = document
        .select(&scraper::Selector::parse("a.pdf-download").unwrap())
        .next()
        .unwrap();
    assert!(
        download
            .text()
            .collect::<String>()
            .contains("Specification PDF"),
        "the attached reference PDF must be distinguished from named editions"
    );
    assert!(
        download
            .attr("aria-label")
            .unwrap()
            .to_lowercase()
            .contains("specification")
    );
    let selector = scraper::Selector::parse(
        "a.pdf-download, dl.publication-metadata a[href$=\".pdf\"]",
    )
    .unwrap();
    let hrefs: Vec<_> = document
        .select(&selector)
        .map(|link| link.attr("href").unwrap().to_owned())
        .collect();
    assert_eq!(
        hrefs.len(),
        5,
        "both named editions must have visible PDF download controls \
         alongside the attached reference, besides their metadata links: \
         {hrefs:?}"
    );
    let base = url::Url::from_file_path(&page).unwrap();
    for href in &hrefs {
        let resolved = base.join(href)?;
        assert_eq!(
            resolved.scheme(),
            "file",
            "{href} must resolve relative to the published page, not to the \
             canonical publication URL"
        );
        let file = resolved.to_file_path().unwrap();
        assert!(
            file.starts_with(output.path()) &&
                tokio::fs::read(&file).await?.starts_with(b"%PDF-"),
            "{href} must name a PDF in the build output: {}",
            file.display()
        );
    }
    let typst =
        tokio::fs::read_to_string(output.path().join("specification/main.typ"))
            .await?;
    for edition in ["spec", "submission"] {
        assert!(
            typst.contains(&format!(
                "#link(\"../pdf/ekgf-{edition}-specification.pdf\")"
            )),
            "the specification PDF beside index.html carries the same \
             relative edition link"
        );
    }
    Ok(())
}

/// The one PDF edition published in `directory`.
#[allow(dead_code)]
fn only_pdf(directory: &std::path::Path) -> std::path::PathBuf {
    let mut pdfs = std::fs::read_dir(directory)
        .expect("PDF directory")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pdf"))
        .collect::<Vec<_>>();
    assert_eq!(
        pdfs.len(),
        1,
        "one PDF edition in {}",
        directory.display()
    );
    pdfs.remove(0)
}
