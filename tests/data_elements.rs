//! Declared EKGF data elements cross source contributions and retain evidence.
use {
    anyhow::{Result, ensure},
    serde::Deserialize,
    std::path::{Path, PathBuf},
    tokio::{fs, process::Command},
};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

const CATALOG: &str = r#"
@prefix concept: <https://ekgf.org/ontology/concept#> .
@prefix ex: <https://example.test/> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .

ex:productCategory a concept:DataElementConcept ;
    concept:preferredBusinessTerm ex:categoryLabel ;
    concept:hasManifestation ex:categoryColumn ;
    skos:definition "Classification assigned to a product."@en ;
    dct:identifier "DEC-123" .
ex:categoryLabel a concept:BusinessTerm ; rdfs:label "Product category"@en .
ex:categoryColumn a concept:RawSourceFieldManifestation ;
    concept:manifestationValue "product_category" .
ex:templateVariable a concept:TemplateParameterManifestation ;
    concept:concept ex:productCategory ;
    concept:manifestationValue "$category" .
ex:unrelated a skos:Concept ; rdfs:label "Unrelated vocabulary entry"@en .
"#;

fn sightings() -> String {
    format!(
        r#"
@prefix concept: <https://ekgf.org/ontology/concept#> .
@prefix ex: <https://example.test/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .

ex:columnSighting a concept:ManifestationOccurrence ;
    concept:occurrenceOf ex:categoryColumn ;
    concept:foundIn ex:catalogExtract ;
    concept:sourcePath "extracts/catalog.csv" .
ex:catalogExtract rdfs:label "Catalog extract"@en .

ex:parameterSighting a concept:ManifestationOccurrence ;
    concept:occurrenceOf ex:templateVariable ;
    concept:foundIn ex:catalogStatement ;
    concept:sourcePath "queries/catalog.rq" ;
    concept:sourceLine 9 ;
    concept:sourceColumn 0 ;
    concept:sourceRepository "https://github.com/example/catalog"^^xsd:anyURI ;
    concept:sourceCommit "{COMMIT}" ;
    concept:statementPosition concept:ParameterPosition .
ex:catalogStatement rdfs:label "Catalog lookup"@en .
concept:ParameterPosition rdfs:label "Parameter position"@en .

ex:unmappedColumn a concept:RawSourceFieldManifestation ;
    concept:manifestationValue "product_category" .
ex:unmappedSighting a concept:ManifestationOccurrence ;
    concept:occurrenceOf ex:unmappedColumn ;
    concept:foundIn ex:unmappedExtract ;
    concept:sourcePath "extracts/unmapped.csv" .
ex:unmappedExtract rdfs:label "Unmapped extract"@en .
ex:untypedObservation concept:occurrenceOf ex:unmappedColumn ;
    concept:sourcePath "extracts/untyped.csv" .
"#
    )
}

#[derive(Deserialize)]
struct Publication {
    plan:          String,
    plan_snapshot: String,
}

async fn command(args: &[&str]) -> Result<()> {
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(args)
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}

fn detail_route(page: &str) -> Result<PathBuf> {
    let doc = scraper::Html::parse_document(page);
    let selector = scraper::Selector::parse("main a").unwrap();
    let link = doc
        .select(&selector)
        .find(|entry| entry.text().collect::<String>() == "Product category")
        .and_then(|entry| entry.value().attr("href"))
        .ok_or_else(|| {
            anyhow::anyhow!("missing product category detail link")
        })?;
    let base = url::Url::parse("https://example.invalid/data/elements/")?;
    let resolved = base.join(link)?;
    ensure!(
        resolved.origin() == base.origin() &&
            resolved.path() == "/data-element/product-category/",
        "invalid detail URL: {link}"
    );
    Ok(Path::new(resolved.path().trim_start_matches('/')).join("index.html"))
}

#[tokio::test]
async fn data_elements_publish_from_explicit_facts_and_restore_without_sources()
-> Result<()> {
    let fixture = tempfile::tempdir()?;
    let source = fixture.path().join("source");
    fs::create_dir(&source).await?;
    fs::write(
        source.join("README.md"),
        "# Catalog\n\nAuthored introduction.\n",
    )
    .await?;
    fs::write(source.join("catalog.ttl"), CATALOG).await?;
    fs::write(source.join("sightings.ttl"), sightings()).await?;

    let build = fixture.path().join("build");
    command(&[
        "build",
        "--offline",
        "--strict",
        source.to_str().unwrap(),
        "-o",
        build.to_str().unwrap(),
    ])
    .await?;
    let site = build.join("site");
    let overview =
        fs::read_to_string(site.join("data/elements/index.html")).await?;
    assert!(overview.contains(">Data Elements<"));
    assert!(overview.contains("DEC-123"));
    assert!(!overview.contains("Unrelated vocabulary entry"));
    for text in [
        "Unresolved sightings",
        "product_category",
        "unmappedSighting",
        "Unmapped extract",
        "extracts/unmapped.csv",
    ] {
        assert!(
            overview.contains(text),
            "missing unresolved evidence {text}"
        );
    }
    assert!(!overview.contains("extracts/untyped.csv"));
    assert!(!overview.contains("extracts/catalog.csv"));

    let route = detail_route(&overview)?;
    let detail = fs::read_to_string(site.join(&route)).await?;
    let directory = site.join(route.parent().unwrap());
    let mut parts = detail.clone();
    for part in ["manifestations", "sightings"] {
        parts.push_str(
            &fs::read_to_string(
                directory.join("-").join(part).join("index.html"),
            )
            .await?,
        );
    }
    // Without use cases, nothing is said about where it is used.
    assert!(!detail.contains(">Use Cases<"));
    let detail_alone = detail;
    let detail = parts;
    for text in [
        "Classification assigned to a product.",
        "https://example.test/productCategory",
        "DEC-123",
        "Manifestations",
        "Sightings",
        "product_category",
        "$category",
        "Catalog extract",
        "Catalog lookup",
        "extracts/catalog.csv",
        "queries/catalog.rq:9:0",
        "Parameter position",
        "Data Element Concept",
    ] {
        assert!(detail.contains(text), "missing detail {text}");
    }
    assert!(detail.contains(&format!(
        "https://github.com/example/catalog/blob/{COMMIT}/queries/catalog.rq"
    )));
    assert!(!detail.contains("extracts/unmapped.csv"));
    assert!(!detail.contains("queries/catalog.rq#L"));
    assert!(!detail.contains("/extracts/catalog.csv\""));
    assert!(
        fs::read_to_string(site.join("index.html"))
            .await?
            .contains("href=\"data/\""),
        "the Data tab must lead to the Data landing page"
    );
    assert!(
        fs::read_to_string(site.join("data/index.html"))
            .await?
            .contains("href=\"../data/elements/\""),
        "the Data landing page must link Data Elements"
    );

    let publication: Publication = grapharch_core::yaml::from_str(
        &fs::read_to_string(site.join("manifest.yaml")).await?,
    )?;
    fs::rename(&source, fixture.path().join("source-unavailable")).await?;
    let store = fixture.path().join("store");
    let archive = build.join("documentation.nq");
    command(&[
        "publication",
        "import",
        "--store",
        store.to_str().unwrap(),
        "--input",
        archive.to_str().unwrap(),
    ])
    .await?;
    let restored = fixture.path().join("restored");
    command(&[
        "publication",
        "render",
        "--store",
        store.to_str().unwrap(),
        "--plan",
        &publication.plan,
        "--snapshot",
        &publication.plan_snapshot,
        "--output-root",
        restored.to_str().unwrap(),
    ])
    .await?;
    assert_eq!(
        overview,
        fs::read_to_string(restored.join("site/data/elements/index.html"))
            .await?
    );
    assert_eq!(
        detail_alone,
        fs::read_to_string(restored.join("site").join(route)).await?
    );
    Ok(())
}

#[tokio::test]
async fn data_elements_publish_unresolved_sightings_without_concepts()
-> Result<()> {
    let fixture = tempfile::tempdir()?;
    let source = fixture.path().join("source");
    fs::create_dir(&source).await?;
    fs::write(source.join("README.md"), "# Sightings\n").await?;
    fs::write(source.join("sightings.ttl"), sightings()).await?;
    let build = fixture.path().join("build");
    command(&[
        "build",
        "--offline",
        "--strict",
        source.to_str().unwrap(),
        "-o",
        build.to_str().unwrap(),
    ])
    .await?;
    let overview =
        fs::read_to_string(build.join("site/data/elements/index.html")).await?;
    assert!(overview.contains("Unresolved sightings"));
    assert!(overview.contains("No data elements are identified."));
    assert!(overview.contains("extracts/unmapped.csv"));
    Ok(())
}
