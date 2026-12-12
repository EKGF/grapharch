use {
    anyhow::Result,
    grapharch::publication::{
        app::ontology_family,
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
};

async fn render(
    term: Option<&str>,
    renderer: &str,
) -> Result<(tempfile::TempDir, String)> {
    let source = tempfile::tempdir()?;
    let corpus = source.path().join("sources");
    async_fs_io::create_dir(&corpus).await?;
    async_fs_io::write_bytes(corpus.join("ontology.ttl"), (r#"
@prefix owl:<http://www.w3.org/2002/07/owl#> .
@prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct:<http://purl.org/dc/terms/> .
<https://example.org/vocab/> a owl:Ontology; rdfs:label "Example vocabulary"; dct:abstract "Texte français."@fr, "An authored ontology abstract."@en; dct:description "An example ontology." .
<https://example.org/vocab/Thing> a owl:Class, rdfs:Class; rdfs:label "Thing"; dct:description "An example thing." .
<https://example.org/vocab/name> a owl:DatatypeProperty, <http://www.w3.org/1999/02/22-rdf-syntax-ns#Property>; rdfs:label "name"; dct:description "A name." .
"#).as_ref()).await?;
    let hint = term
        .map(|term| {
            format!("<urn:terms:collection> ga:collectionTerm \"{term}\" .")
        })
        .unwrap_or_default();
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (format!(r##"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix gov:<https://ekgf.org/ontology/artifact-governance#> .
@prefix pub:<https://ekgf.org/ontology/artifact-publication#> .
@prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct:<http://purl.org/dc/terms/> .
@prefix sh:<http://www.w3.org/ns/shacl#> .
<urn:terms:project> a ga:Project; dct:title "Example vocabularies"; ga:target <urn:terms:target> .
<urn:terms:scope> a ga:Scope .
<urn:terms:profile> a ga:Profile; pub:publishesFamily <urn:terms:collection> .
<urn:terms:collection> a gov:Family; rdfs:label "Example vocabularies" .
{hint}
<urn:terms:target> a ga:Target; dct:title "Example vocabularies"; dct:description "Collection reference."; rdfs:comment "Unofficial preview."; ga:scope <urn:terms:scope>; ga:profile <urn:terms:profile>; ga:renderer ga:{renderer}; ga:documentType ga:SpecificationDocument; ga:slug "reference"; ga:destination "reference"; ga:publisher <urn:terms:publisher>; ga:publicationStatus "Documentation Preview"; ga:publicationDate "2026-10-31"^^<http://www.w3.org/2001/XMLSchema#date>; ga:thisVersion <https://example.org/reference/>; ga:latestVersion <https://example.org/reference/>; ga:license <https://opensource.org/licenses/MIT> .
<urn:terms:publisher> a gov:Authority ; <https://ekgf.org/ontology/grapharch#slug> "example"; rdfs:label "Example publisher"; ga:shortName "Example"; ga:url "https://example.org/"; ga:accentColor "#2b5f9f" .
<https://example.org/vocab/> gov:inFamily <urn:terms:collection>; sh:declare [sh:prefix "example"; sh:namespace "https://example.org/vocab/"] .
"##)).as_ref()).await?;
    let built = ontology_family::collect(
        &corpus,
        &definitions,
        "urn:terms:project",
        "urn:terms:target",
        2,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let publisher = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .with_book_workers(
            std::path::PathBuf::from(env!("CARGO_BIN_EXE_grapharch")),
            1,
        )?;
    let PublishOutcome::Published(publication) =
        publisher.render(&built.plan, output.path()).await?
    else {
        panic!("publication required")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    Ok((output, html))
}

#[tokio::test]
async fn collection_hint_changes_overview_and_pdf_without_changing_semantics()
-> Result<()> {
    let (output, html) =
        render(Some("library"), "SpecificationRenderer").await?;
    assert!(html.contains("Library overview"));
    assert!(html.contains("in this library"));
    assert!(!html.contains("Family overview"));
    let typst =
        tokio::fs::read_to_string(output.path().join("reference/main.typ"))
            .await?;
    assert!(
        typst.contains("Library overview") && typst.contains("in this library")
    );
    assert!(
        tokio::fs::read(only_pdf(&output.path().join("reference")))
            .await?
            .starts_with(b"%PDF-")
    );
    Ok(())
}

#[tokio::test]
async fn paginated_navigation_and_status_labels_follow_collection_term()
-> Result<()> {
    let (output, html) = render(
        Some("ontology suite"),
        "SpecificationPagesRenderer",
    )
    .await?;
    assert!(html.contains("library-home"));
    assert!(html.contains("library-publication-details"));
    assert!(html.contains("ontology-card"));
    assert!(html.contains("An authored ontology abstract."));
    assert!(!html.contains("Texte français."));
    assert!(!html.contains("An example ontology."));
    assert!(html.contains("data-class-count=\"1\""));
    assert!(html.contains("data-property-count=\"1\""));
    assert!(!html.contains("family-navigation"));
    let document = scraper::Html::parse_document(&html);
    assert!(
        document
            .select(
                &scraper::Selector::parse("header .library-introduction")
                    .unwrap()
            )
            .next()
            .unwrap()
            .text()
            .collect::<String>()
            .contains("Collection reference.")
    );
    let selector = scraper::Selector::parse(".ontology-card-link").unwrap();
    assert!(
        document
            .select(
                &scraper::Selector::parse("a.ontology-card-link dl").unwrap()
            )
            .next()
            .is_some()
    );
    let badge = document
        .select(&scraper::Selector::parse("a.authority-banner").unwrap())
        .next()
        .unwrap();
    assert_eq!(badge.value().attr("href"), Some("index.html"));
    assert!(
        badge
            .value()
            .attr("aria-label")
            .unwrap()
            .contains("Ontology suite overview")
    );
    let route = document
        .select(&selector)
        .next()
        .unwrap()
        .value()
        .attr("href")
        .unwrap();
    let ontology =
        tokio::fs::read_to_string(output.path().join("reference").join(route))
            .await?;
    assert!(ontology.contains("library-home-link"));
    let page = scraper::Html::parse_document(&ontology);
    let href = |selector: &str| {
        page.select(&scraper::Selector::parse(selector).unwrap())
            .next()
            .unwrap()
            .value()
            .attr("href")
            .unwrap()
            .to_owned()
    };
    assert_eq!(
        href("a.authority-banner"),
        href(".library-home-link a")
    );

    assert!(ontology.contains("On this page"));
    assert!(!ontology.contains("class=\"ontology-card\""));
    assert!(!ontology.contains("class=\"specification-pages library-home\""));

    assert!(html.contains("Ontology suite overview"));
    let search = tokio::fs::read_to_string(
        output.path().join("reference/search-index.json"),
    )
    .await?;
    assert!(search.contains("Ontology suite overview"));
    Ok(())
}

#[tokio::test]
async fn default_collection_term_remains_family() -> Result<()> {
    let (_, html) = render(None, "SpecificationPagesRenderer").await?;
    assert!(html.contains("ontology-card"));
    assert!(html.contains("Family overview"));
    assert!(html.contains("in this family"));
    Ok(())
}

#[tokio::test]
async fn bookshelf_search_uses_the_same_collection_hint() -> Result<()> {
    let (output, html) = render(Some("library"), "BookshelfRenderer").await?;
    assert!(!html.contains("Family overview"));
    let search = tokio::fs::read_to_string(
        output.path().join("reference/search-index.json"),
    )
    .await?;
    assert!(search.contains("Library overview"));
    assert!(!search.contains("Family overview"));
    Ok(())
}

#[tokio::test]
async fn ontology_reference_explains_missing_definition_origin_after_restore()
-> Result<()> {
    let (output, html) = render(None, "SpecificationRenderer").await?;
    assert!(html.contains("rdfs:isDefinedBy"));
    assert!(html.contains("Not declared in collected sources."));
    let typst =
        tokio::fs::read_to_string(output.path().join("reference/main.typ"))
            .await?;
    assert!(typst.contains("Not declared in collected sources."));
    if let Some(directory) = std::env::var_os("GRAPHARCH_DEFINED_BY_REVIEW") {
        let directory = std::path::PathBuf::from(directory);
        async_fs_io::ensure_dir(&directory).await?;
        for filename in ["index.html", "style.css", "main.typ", "document.pdf"]
        {
            async_fs_io::copy(
                output.path().join("reference").join(filename),
                directory.join(filename),
            )
            .await?;
        }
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
