#[path = "support/definitions.rs"]
mod definitions;

use {
    anyhow::Result,
    grapharch::publication::{
        app::ontology_family::{
            FamilySource,
            {self},
        },
        core::dataset::Dataset,
    },
    oxrdf::{GraphName, NamedNode, Quad},
};
struct Fixture {
    root:        tempfile::TempDir,
    definitions: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Result<Self> {
        let fixture = Self {
            root:        tempfile::tempdir()?,
            definitions: tempfile::tempdir()?,
        };
        for name in ["core", "extra"] {
            std::fs::write(
                fixture.root.path().join(format!("{name}.ttl")),
                format!(
                    r#"@prefix owl:<http://www.w3.org/2002/07/owl#> . @prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> . @prefix sh:<http://www.w3.org/ns/shacl#> .
<https://example.org/{name}#> a owl:Ontology;rdfs:label "{name} ontology"@en;sh:declare [sh:prefix "{name}";sh:namespace "https://example.org/{name}#"] .
<https://example.org/{name}#Term> a owl:Class;rdfs:label "{name} term"@en;rdfs:comment "A supplied definition."@en ."#
                ),
            )?;
        }
        fixture.configure(true)?;
        Ok(fixture)
    }

    fn configure(&self, extra: bool) -> Result<()> {
        let members = if extra {
            "<https://example.org/extra#> gov:inFamily <urn:family> ."
        } else {
            ""
        };
        std::fs::write(
            self.definitions.path().join("project.ttl"),
            format!(
                r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> . @prefix gov:<https://ekgf.org/ontology/artifact-governance#> . @prefix pub:<https://ekgf.org/ontology/artifact-publication#> . @prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> . @prefix dct:<http://purl.org/dc/terms/> .
<urn:project> a ga:Project;ga:target <urn:target> . <urn:scope> a ga:Scope . <urn:profile> a ga:Profile;pub:publishesFamily <urn:family> .
<urn:family> a gov:Family;rdfs:label "Example family"@en . <https://example.org/core#> gov:inFamily <urn:family> . {members}
<urn:target> a ga:Target;dct:title "Example reference";dct:description "A family reference.";rdfs:comment "A test draft.";ga:scope <urn:scope>;ga:profile <urn:profile>;ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "target";ga:destination "specification";ga:publicationStatus "Draft";ga:publicationDate "2026-10-25"^^<http://www.w3.org/2001/XMLSchema#date>;ga:thisVersion <https://example.org/spec/>;ga:latestVersion <https://example.org/spec/>;ga:license <https://creativecommons.org/publicdomain/zero/1.0/>;ga:publisher <urn:authority> .
<urn:authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <https://ekgf.org/ontology/grapharch#slug> "example";rdfs:label "Example Authority";ga:shortName "Example" ."#
            ),
        )?;
        Ok(())
    }

    async fn build(
        &self,
        dataset: Dataset,
    ) -> Result<ontology_family::CollectedFamily> {
        ontology_family::collect_from(
            dataset,
            FamilySource::Directory(self.root.path()),
            &self.definitions.path().join("project.ttl"),
            "urn:project",
            "urn:target",
            2,
        )
        .await
    }
}
/// The published file a relative `href` names when it appears on `page`.
fn published_file(page: &str, href: &str) -> String {
    let root = url::Url::parse("https://output.invalid/root/").unwrap();
    let url = root.join(page).unwrap().join(href).unwrap();
    let path = url
        .path()
        .strip_prefix("/root/")
        .unwrap_or_else(|| panic!("{href} on {page} leaves the output"));
    if path.is_empty() || path.ends_with('/') {
        format!("{path}index.html")
    } else {
        path.into()
    }
}

#[tokio::test]
async fn unchanged_family_builds_reuse_revision_and_plan_in_a_shared_store()
-> Result<()> {
    let f = Fixture::new()?;
    let dataset = Dataset::memory()?;
    let a = f.build(dataset.clone()).await?;
    let b = f.build(dataset).await?;
    assert_eq!(
        a.plan.id, b.plan.id,
        "generated inputs must not recursively depend on their own previous \
         outputs"
    );
    assert_eq!(a.plan.snapshot, b.plan.snapshot);
    Ok(())
}
#[tokio::test]
async fn removed_owned_sources_leave_current_views_but_historical_snapshots_survive()
-> Result<()> {
    let f = Fixture::new()?;
    let dataset = Dataset::memory()?;
    f.build(dataset.clone()).await?;
    let old = dataset.snapshot_for("urn:project").await?;
    std::fs::remove_file(f.root.path().join("extra.ttl"))?;
    f.configure(false)?;
    f.build(dataset.clone()).await?;
    let next = dataset.snapshot_for("urn:project").await?;
    let quad = Quad::new(
        NamedNode::new("https://example.org/extra#Term")?,
        NamedNode::new("http://www.w3.org/1999/02/22-rdf-syntax-ns#type")?,
        NamedNode::new("http://www.w3.org/2002/07/owl#Class")?,
        GraphName::DefaultGraph,
    );
    assert!(dataset.contains(&old, quad.clone()).await?);
    assert!(
        !dataset.contains(&next, quad).await?,
        "removed owned input must not remain active"
    );
    Ok(())
}
#[tokio::test]
async fn failed_discovery_blocks_new_assembly_without_destroying_the_last_revision()
-> Result<()> {
    let f = Fixture::new()?;
    let dataset = Dataset::memory()?;
    f.build(dataset.clone()).await?;
    let previous = grapharch::publication::planner::assembly::Assembler::new(
        dataset.clone(),
    )
    .current("urn:project")
    .await?;
    let result = ontology_family::collect_from(
        dataset.clone(),
        FamilySource::Directory(&f.root.path().join("missing")),
        &f.definitions.path().join("project.ttl"),
        "urn:project",
        "urn:target",
        2,
    )
    .await;
    assert!(result.is_err());
    assert!(
        dataset.ensure_ready("urn:project").await.is_err(),
        "a failed discovery must register an incomplete/failed input"
    );
    assert_eq!(
        grapharch::publication::planner::assembly::Assembler::new(dataset)
            .current("urn:project")
            .await?,
        previous
    );
    Ok(())
}
#[path = "sparql_support/mod.rs"]
mod support;
async fn publish_restore(dataset: Dataset) -> Result<()> {
    let f = Fixture::new()?;
    let built = f.build(dataset.clone()).await?;
    let old_sources = dataset.snapshot_for("urn:project").await?;
    let repeated = f.build(dataset.clone()).await?;
    assert_eq!(built.plan.id, repeated.plan.id);
    std::fs::remove_file(f.root.path().join("extra.ttl"))?;
    f.configure(false)?;
    let changed = f.build(dataset.clone()).await?;
    assert_ne!(built.plan.snapshot, changed.plan.snapshot);
    let removed = Quad::new(
        NamedNode::new("https://example.org/extra#Term")?,
        NamedNode::new("http://www.w3.org/1999/02/22-rdf-syntax-ns#type")?,
        NamedNode::new("http://www.w3.org/2002/07/owl#Class")?,
        GraphName::DefaultGraph,
    );
    assert!(dataset.contains(&old_sources, removed.clone()).await?);
    assert!(
        !dataset
            .contains(
                &dataset.snapshot_for("urn:project").await?,
                removed
            )
            .await?
    );
    let output = tempfile::tempdir()?;
    let archive = output.path().join("archive.nq");
    dataset.export(archive.clone()).await?;
    drop(f);
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let outcome =
        grapharch::publication::renderers::registry::Publisher::new(restored)
            .with_edition(
                grapharch::publication::core::pdf_name::Edition::Default,
            )
            .render(&built.plan, output.path())
            .await?;
    let grapharch::publication::renderers::registry::PublishOutcome::Published(
        published,
    ) = outcome
    else {
        panic!("expected publication")
    };
    let html = std::fs::read_to_string(published.directory.join("index.html"))?;
    assert!(html.contains("core ontology"));
    assert!(html.contains("A supplied definition."));
    Ok(())
}
#[tokio::test]
async fn external_family_publishes_from_restored_pinned_kg() -> Result<()> {
    let server = support::Server::new(true)?;
    publish_restore(Dataset::sparql(server.config()).await?).await?;
    assert_eq!(server.transaction_count(), 0);
    // Regression: one connection per request exhausted the Windows dynamic
    // port range (os error 10048) part-way through this publication.
    let (connections, requests) = server.traffic();
    assert!(
        connections * 10 < requests,
        "{connections} connections for {requests} requests; the store client \
         must reuse its connections"
    );
    Ok(())
}
#[tokio::test]
#[ignore = "requires an explicitly configured local RDF4J NativeStore \
            repository"]
async fn native_rdf4j_family_publishes_from_restored_pinned_kg() -> Result<()> {
    let endpoint = std::env::var("GRAPHARCH_TEST_RDF4J_URL")?;
    let url = url::Url::parse(&endpoint)?;
    anyhow::ensure!(
        matches!(
            url.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]")
        ),
        "integration test refuses non-loopback services"
    );
    let config = serde_yaml::from_str(&format!(
        "query_endpoint: {endpoint}\ntransactions_endpoint: \
         {endpoint}/transactions\n"
    ))?;
    publish_restore(Dataset::sparql(config).await?).await
}
#[tokio::test]
async fn family_cli_json_is_machine_readable_when_logging_is_enabled()
-> Result<()> {
    let f = Fixture::new()?;
    let output = tempfile::tempdir()?;
    let result = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args([
            "-vv",
            "publication",
            "build-family",
            "--edition",
            "default",
            "--source",
        ])
        .arg(f.root.path())
        .arg("--definitions")
        .arg(f.definitions.path().join("project.ttl"))
        .args([
            "--project",
            "urn:project",
            "--target",
            "urn:target",
            "--output-root",
        ])
        .arg(output.path().join("published family"))
        .arg("--json")
        .env("RUST_LOG", "info")
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&result.stdout)?;
    assert_eq!(value["schema_version"], 1);
    assert!(
        value["plan"]
            .as_str()
            .unwrap()
            .starts_with("urn:grapharch:publication-plan:")
    );
    for key in ["publication_path", "pdf_path", "kg_path"] {
        let path = std::path::Path::new(value[key].as_str().unwrap());
        assert!(path.is_absolute());
        assert!(path.exists(), "missing {key}");
    }
    assert!(
        std::path::Path::new(value["publication_path"].as_str().unwrap())
            .join("index.html")
            .is_file()
    );
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("family sources collected")
    );
    Ok(())
}
#[tokio::test]
async fn site_cli_json_reports_the_actual_published_directory() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("sources");
    std::fs::create_dir(&source)?;
    std::fs::write(
        source.join("README.md"),
        "---\ntitle: Welcome\npermalink: /\n---\n# Welcome\nA minimal \
         companion website.\n",
    )?;
    let definitions = source.join("project.ttl");
    std::fs::write(
        &definitions,
        r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> . @prefix dct:<http://purl.org/dc/terms/> .
<urn:site> a ga:Project;dct:title "Minimal docs";ga:scope <urn:scope>;ga:target <urn:website> .
<urn:scope> a ga:Scope . <urn:profile> a ga:Profile .
<urn:website> a ga:Target;dct:title "Minimal docs";ga:scope <urn:scope>;ga:profile <urn:profile>;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "unusual/destination" ."#,
    )?;
    let result = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["-vv", "publication", "build-site", "--source"])
        .arg(source)
        .arg("--definitions")
        .arg(definitions)
        .args([
            "--project",
            "urn:site",
            "--target",
            "urn:website",
            "--output-root",
        ])
        .arg(root.path().join("output"))
        .arg("--json")
        .env("RUST_LOG", "info")
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&result.stdout)?;
    assert_eq!(value["schema_version"], 1);
    let publication =
        std::path::Path::new(value["publication_path"].as_str().unwrap());
    assert!(publication.ends_with("unusual/destination"));
    assert!(publication.join("index.html").exists());
    let pdf = std::path::Path::new(value["pdf_path"].as_str().unwrap());
    assert_eq!(pdf, publication.join("minimal-docs.pdf"));
    assert!(tokio::fs::read(pdf).await?.starts_with(b"%PDF-"));
    assert!(std::path::Path::new(value["kg_path"].as_str().unwrap()).is_file());
    Ok(())
}
#[tokio::test]
async fn failed_json_builds_emit_no_success_object() -> Result<()> {
    let root = tempfile::tempdir()?;
    let result = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "build-site", "--source"])
        .arg(root.path().join("missing"))
        .arg("--definitions")
        .arg(root.path().join("missing.ttl"))
        .args([
            "--project",
            "urn:site",
            "--target",
            "urn:website",
            "--output-root",
        ])
        .arg(root.path().join("output"))
        .arg("--json")
        .env("RUST_LOG", "info")
        .output()
        .await?;
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(!result.stderr.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_failed_build_from_another_checkout_does_not_leave_unmanaged_inputs()
-> Result<()> {
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        grapharch::publication::core::writer::GraphWriter::spawn(
            dataset.clone(),
            4,
            4 * 1024 * 1024,
        )?;
    let unrelated = Quad::new(
        NamedNode::new("urn:outside")?,
        NamedNode::new("urn:predicate")?,
        NamedNode::new("urn:object")?,
        GraphName::DefaultGraph,
    );
    let mut stream = writer
        .begin(
            "urn:project",
            "urn:independent",
            "urn:external-source",
            "revision-one",
        )
        .await?;
    stream.write(unrelated.clone()).await?;
    stream.complete().await?;
    drop(writer);
    worker.await??;
    let original = Fixture::new()?;
    original.build(dataset.clone()).await?;
    let historical = dataset.snapshot_for("urn:project").await?;
    let broken = Fixture::new()?;
    let definitions = broken.definitions.path().join("project.ttl");
    let invalid = definitions::set_property(
        &std::fs::read_to_string(&definitions)?,
        "urn:target",
        "https://ekgf.org/ontology/grapharch#renderer",
        definitions::literal("unsupported"),
    )?;
    std::fs::write(&definitions, invalid)?;
    assert!(broken.build(dataset.clone()).await.is_err());
    let recovered = Fixture::new()?;
    recovered.build(dataset.clone()).await?;
    dataset.ensure_ready("urn:project").await?;
    let current = dataset.snapshot_for("urn:project").await?;
    assert!(dataset.contains(&current, unrelated.clone()).await?);
    assert!(dataset.contains(&historical, unrelated).await?);
    let old_ontology_term = Quad::new(
        NamedNode::new("https://example.org/extra#Term")?,
        NamedNode::new("http://www.w3.org/1999/02/22-rdf-syntax-ns#type")?,
        NamedNode::new("http://www.w3.org/2002/07/owl#Class")?,
        GraphName::DefaultGraph,
    );
    assert!(dataset.contains(&historical, old_ontology_term).await?);
    Ok(())
}

#[tokio::test]
async fn unchanged_builds_do_not_rewrite_acknowledged_ownership_inventory()
-> Result<()> {
    async fn attempts(dataset: &Dataset) -> Result<String> {
        let mut rows = dataset
            .select(
                "PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT \
                 (COUNT(*) AS ?count) WHERE { GRAPH <urn:grapharch:control> { \
                 ?attempt ga:project <urn:project> ; ga:collector ?collector \
                 . FILTER STRSTARTS(STR(?collector), \
                 'urn:grapharch:family-inventory:') } }"
                    .into(),
            )
            .await?;
        Ok(rows.next().await?.unwrap()["count"].to_string())
    }
    let fixture = Fixture::new()?;
    let dataset = Dataset::memory()?;
    fixture.build(dataset.clone()).await?;
    let first = attempts(&dataset).await?;
    fixture.build(dataset.clone()).await?;
    assert_eq!(
        attempts(&dataset).await?,
        first,
        "unchanged ownership must not create redundant inventory write \
         attempts"
    );
    Ok(())
}

#[tokio::test]
async fn cli_discovers_publication_hints_embedded_in_an_ontology() -> Result<()>
{
    let fixture = Fixture::new()?;
    let ontology = fixture.root.path().join("core.ttl");
    let mut content = std::fs::read_to_string(&ontology)?;
    content.push_str(&std::fs::read_to_string(
        fixture.definitions.path().join("project.ttl"),
    )?);
    std::fs::write(ontology, content)?;
    let output = tempfile::tempdir()?;
    let result = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args([
            "publication",
            "build-family",
            "--edition",
            "default",
            "--source",
        ])
        .arg(fixture.root.path())
        .arg("--output-root")
        .arg(output.path())
        .arg("--json")
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout)?;
    let path =
        std::path::Path::new(report["publication_path"].as_str().unwrap());
    let html = std::fs::read_to_string(path.join("index.html"))?;
    assert!(html.contains("Example reference"));
    assert!(html.contains("core ontology") && html.contains("extra ontology"));
    assert!(
        std::fs::read(report["pdf_path"].as_str().unwrap())?
            .starts_with(b"%PDF-")
    );
    assert!(
        std::fs::read_to_string(report["kg_path"].as_str().unwrap())?
            .contains("urn:project")
    );
    Ok(())
}

#[tokio::test]
async fn family_reference_groups_terms_and_honors_source_heading_hints()
-> Result<()> {
    use grapharch::publication::renderers::registry::{
        PublishOutcome,
        Publisher,
    };
    let f = Fixture::new()?;
    let path = f.root.path().join("core.ttl");
    let mut source = std::fs::read_to_string(&path)?;
    source.push_str(r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
<https://example.org/core#> ga:overviewTitle "Summary"@en ;
    ga:referenceSection <urn:section:instances> .
<urn:section:instances> a ga:ReferenceSection ; ga:sectionKind "individuals" ;
    <http://purl.org/dc/terms/title> "Examples"@en ; ga:order 0 .
<https://example.org/core#prop> a owl:ObjectProperty ; rdfs:label "Connects"@en ; rdfs:comment "A relation."@en .
<https://example.org/core#Instance> a owl:NamedIndividual, owl:Class, <https://example.org/core#Term> ; rdfs:label "An example"@en ; rdfs:comment "An instance."@en .
<https://example.org/core#Shape> a sh:NodeShape ; rdfs:label "Validation"@en ; rdfs:comment "A shape."@en .
<https://example.org/core#Concept> a <http://www.w3.org/2004/02/skos/core#Concept> ; rdfs:label "A concept"@en ; rdfs:comment "A concept."@en .
"#);
    std::fs::write(&path, source)?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    std::fs::remove_dir_all(f.root.path())?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(p) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("not published")
    };
    let html = std::fs::read_to_string(p.directory.join("index.html"))?;
    let doc = scraper::Html::parse_document(&html);
    let headings = doc
        .select(&scraper::Selector::parse("main h3, main h4").unwrap())
        .map(|e| {
            (
                e.value().name().to_string(),
                e.text().collect::<String>(),
            )
        })
        .collect::<Vec<_>>();
    let index = |needle: &str| {
        headings
            .iter()
            .position(|(_, text)| text.trim_end_matches('§').ends_with(needle))
            .unwrap_or_else(|| panic!("missing {needle}: {headings:?}"))
    };
    assert!(!html.contains("Ontology metadata"));
    assert!(index("Summary") < index("Examples"));
    assert!(index("Examples") < index("An example"));
    assert!(index("An example") < index("Classes"));
    assert!(index("Classes") < index("core term"));
    assert!(index("Properties") < index("Connects"));
    assert!(index("Shapes") < index("Validation"));
    assert!(index("Concepts without a documented scheme") < index("A concept"));
    assert_eq!(
        headings
            .iter()
            .filter(|(_, text)| {
                text.trim_end_matches('§').ends_with("An example")
            })
            .count(),
        1,
        "punned resources must appear once"
    );
    assert_eq!(headings[index("An example")].0, "h4");
    assert!(!html.contains("Named individual: An example"));
    let metadata = doc
        .select(&scraper::Selector::parse("main table").unwrap())
        .next()
        .expect("aligned ontology metadata");
    assert_eq!(
        metadata
            .select(&scraper::Selector::parse("tbody tr").unwrap())
            .count(),
        2,
        "equal ontology and namespace IRIs must be shown once, plus prefix"
    );
    assert!(
        metadata
            .text()
            .collect::<String>()
            .contains("Ontology IRI / Namespace")
    );
    assert!(
        std::fs::read_to_string(p.directory.join("style.css"))?
            .contains("user-select:none"),
        "status ribbon must not select text"
    );
    Ok(())
}

#[tokio::test]
async fn family_reference_rejects_ambiguous_section_order() -> Result<()> {
    let f = Fixture::new()?;
    let path = f.root.path().join("core.ttl");
    let mut source = std::fs::read_to_string(&path)?;
    source.push_str(r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
<https://example.org/core#> ga:referenceSection <urn:section> .
<urn:section> ga:sectionKind "individuals" ; <http://purl.org/dc/terms/title> "Examples"@en ; ga:order 10 .
"#);
    std::fs::write(path, source)?;
    let result = f.build(Dataset::memory()?).await;
    assert!(
        format!(
            "{:#}",
            result.err().expect("duplicate orders must fail")
        )
        .contains("distinct orders")
    );
    Ok(())
}

#[tokio::test]
async fn family_reference_keeps_distinct_ontology_and_namespace_iris_adjacent()
-> Result<()> {
    use grapharch::publication::renderers::registry::{
        PublishOutcome,
        Publisher,
    };
    let f = Fixture::new()?;
    let path = f.root.path().join("core.ttl");
    std::fs::write(
        &path,
        std::fs::read_to_string(&path)?.replace(
            "<https://example.org/core#> a owl:Ontology",
            "<https://example.org/core> a owl:Ontology",
        ),
    )?;
    let definitions = f.definitions.path().join("project.ttl");
    std::fs::write(
        &definitions,
        std::fs::read_to_string(&definitions)?.replace(
            "<https://example.org/core#> gov:inFamily",
            "<https://example.org/core> gov:inFamily",
        ),
    )?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(p) = Publisher::new(built.dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("not published")
    };
    let doc = scraper::Html::parse_document(&std::fs::read_to_string(
        p.directory.join("index.html"),
    )?);
    let table = doc
        .select(&scraper::Selector::parse("main table").unwrap())
        .next()
        .unwrap();
    let rows = table
        .select(&scraper::Selector::parse("tbody tr").unwrap())
        .map(|row| row.text().collect::<String>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 3);
    assert!(
        rows[0].contains("Ontology IRI") &&
            rows[0].contains("https://example.org/core")
    );
    assert!(
        rows[1].contains("Namespace") &&
            rows[1].contains("https://example.org/core#")
    );
    assert!(rows[2].contains("Prefix"));
    Ok(())
}

#[tokio::test]
async fn ontology_families_can_exceed_eight_thousand_named_resources()
-> Result<()> {
    let f = Fixture::new()?;
    f.configure(false)?;
    let path = f.root.path().join("core.ttl");
    let mut source = std::fs::read_to_string(&path)?;
    for n in 0..8001 {
        source.push_str(&format!(
            "\n<https://example.org/core#Class{n}> a owl:Class; rdfs:label \
             \"Class {n}\"@en; rdfs:comment \"A scale regression fixture \
             class.\"@en .\n"
        ));
    }
    std::fs::write(path, source)?;
    let built = f.build(Dataset::memory()?).await?;
    assert_eq!(built.term_count, 8002);
    Ok(())
}

#[tokio::test]
async fn native_fibo_modules_survive_kg_restore_and_nest_the_reference()
-> Result<()> {
    use grapharch::publication::renderers::registry::{
        PublishOutcome,
        Publisher,
    };
    let f = Fixture::new()?;
    f.configure(false)?;
    let path = f.root.path().join("core.ttl");
    let mut text = std::fs::read_to_string(&path)?;
    text.push_str(r#"
@prefix av:<https://spec.edmcouncil.org/fibo/ontology/FND/Utilities/AnnotationVocabulary/> .
@prefix dct:<http://purl.org/dc/terms/> .
<urn:domain> a av:Module; rdfs:label "Example domain"@en; dct:abstract "A supplied domain abstract."@en; dct:hasPart <urn:module> .
<urn:module> a av:Module; rdfs:label "Example module"@en; dct:abstract "A supplied module abstract."@en; dct:hasPart <https://example.org/core#> .
"#);
    std::fs::write(path, text)?;
    let settings = f.definitions.path().join("project.ttl");
    let mut settings_text = std::fs::read_to_string(&settings)?;
    settings_text.push_str(
        "\n<urn:target> <https://ekgf.org/ontology/grapharch#tocDepth> 4 .\n",
    );
    std::fs::write(settings, settings_text)?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    std::fs::remove_dir_all(f.root.path())?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(p) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("not published")
    };
    let html = std::fs::read_to_string(p.directory.join("index.html"))?;
    let doc = scraper::Html::parse_document(&html);
    for (selector, label) in [
        ("main h2", "Example domain"),
        ("main h3", "Example module"),
        ("main h4", "core ontology"),
        ("main h5", "Classes"),
        ("main h6", "core term"),
    ] {
        assert!(
            doc.select(&scraper::Selector::parse(selector).unwrap())
                .any(|e| e.text().collect::<String>().contains(label)),
            "missing nested {selector}: {label}"
        );
    }
    assert!(html.contains("A supplied module abstract."));
    let typst = std::fs::read_to_string(p.typst_source())?;
    assert!(
        typst.contains("depth: 4"),
        "module book outline depth is configurable"
    );
    assert!(typst.contains("#heading(level: 2)[#text(\"Example module\")"));
    assert!(typst.contains("#heading(level: 3)[#text(\"core ontology\")"));
    Ok(())
}

#[tokio::test]
async fn module_cycles_and_uncollected_members_fail_explicitly() -> Result<()> {
    for (parts, message) in [
        ("<urn:a> <http://purl.org/dc/terms/hasPart> <urn:b> . <urn:b> <http://purl.org/dc/terms/hasPart> <urn:a> .", "cycle"),
        ("<urn:a> <http://purl.org/dc/terms/hasPart> <urn:missing> .", "uncollected member"),
        ("<urn:a> <http://purl.org/dc/terms/hasPart> <https://example.org/core#> . <urn:b> <http://purl.org/dc/terms/hasPart> <https://example.org/core#> .", "multiple parents"),
    ] {
        let f=Fixture::new()?;f.configure(false)?;
        let path=f.root.path().join("core.ttl");
        let mut text=std::fs::read_to_string(&path)?;
        text.push_str(&format!("\n<urn:a> a <https://spec.edmcouncil.org/fibo/ontology/FND/Utilities/AnnotationVocabulary/Module>; rdfs:label \"A\" .\n<urn:b> a <https://spec.edmcouncil.org/fibo/ontology/FND/Utilities/AnnotationVocabulary/Module>; rdfs:label \"B\" .\n{parts}\n"));
        std::fs::write(path,text)?;
        let error=f.build(Dataset::memory()?).await.err().expect("bad module graph must fail");
        assert!(format!("{error:#}").contains(message),"{error:#}");
    }
    Ok(())
}

#[tokio::test]
async fn paginated_specs_restore_from_kg_and_resolve_cross_ontology_links()
-> Result<()> {
    use grapharch::publication::renderers::registry::{
        PublishOutcome,
        Publisher,
    };
    let f = Fixture::new()?;
    let source = f.root.path().join("core.ttl");
    std::fs::write(&source, format!("{}\n<https://example.org/core#Term> rdfs:subClassOf <https://example.org/extra#Term> .",std::fs::read_to_string(&source)?))?;
    let settings = f.definitions.path().join("project.ttl");
    std::fs::write(
        &settings,
        std::fs::read_to_string(&settings)?
            .replace(
                "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer>",
                "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationPagesRenderer>",
            )
            .replace("Example reference", "An organisation's reference"),
    )?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    std::fs::remove_dir_all(f.root.path())?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let publisher = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default);
    let PublishOutcome::Published(p) =
        publisher.render(&built.plan, output.path()).await?
    else {
        panic!("not published")
    };
    assert!(
        p.pdf().is_none(),
        "HTML target must not compile the family book"
    );
    let index: serde_json::Value = serde_json::from_slice(&std::fs::read(
        p.directory.join("search-index.json"),
    )?)?;
    let pages = index.as_array().expect("search entries");
    let route = |title: &str| {
        pages
            .iter()
            .find(|p| p["title"] == title && p["kind"] == "ontology")
            .expect("ontology page")["href"]
            .as_str()
            .unwrap()
            .split('#')
            .next()
            .unwrap()
            .to_owned()
    };
    let core = route("core ontology");
    let extra = route("extra ontology");
    assert_eq!(
        (core.as_str(), extra.as_str()),
        ("core/index.html", "extra/index.html"),
        "each ontology page is routed by the namespace prefix its family binds"
    );
    assert!(
        p.manifest
            .files
            .iter()
            .all(|file| !file.starts_with("section-")),
        "hash-named page routes must be gone: {:?}",
        p.manifest.files
    );
    let html = std::fs::read_to_string(p.directory.join(&core))?;
    assert!(html.contains("href=\"../style.css\""));
    assert!(html.contains("data-search-index=\"../search-index.json\""));
    assert!(html.contains("<h1>core ontology</h1>"));
    assert!(html.contains("core term"));
    assert!(!html.contains("data-page-body=\"extra ontology\""));
    let doc = scraper::Html::parse_document(&html);
    assert!(
        doc.select(&scraper::Selector::parse("main .fragment a").unwrap())
            .any(|a| {
                a.value()
                    .attr("href")
                    .is_some_and(|h| h.starts_with(&format!("../{extra}#")))
            }),
        "cross-ontology reference must point at its owning page"
    );
    for file in &p.manifest.files {
        if !file.ends_with(".html") {
            continue;
        }
        let html = std::fs::read_to_string(p.directory.join(file))?;
        let doc = scraper::Html::parse_document(&html);
        assert_eq!(
            doc.select(
                &scraper::Selector::parse("dialog#spec-search").unwrap()
            )
            .count(),
            1
        );
        for a in doc.select(&scraper::Selector::parse("a[href]").unwrap()) {
            let href = a.value().attr("href").unwrap();
            if href.contains(":") {
                continue;
            }
            let (path, id) = href.split_once('#').unwrap_or((href, ""));
            let path = if path.is_empty() {
                file.clone()
            } else {
                published_file(file, path)
            };
            assert!(
                p.directory.join(&path).exists(),
                "missing route {path} linked from {file}"
            );
            if !id.is_empty() {
                let target = scraper::Html::parse_document(
                    &std::fs::read_to_string(p.directory.join(path))?,
                );
                assert!(
                    target
                        .select(&scraper::Selector::parse("[id]").unwrap())
                        .any(|e| e.value().attr("id") == Some(id)),
                    "missing anchor {href}"
                );
            }
        }
    }
    assert!(
        matches!(
            publisher.render(&built.plan, output.path()).await?,
            PublishOutcome::Published(_)
        ),
        "paginated target must be replaceable on a subsequent run"
    );
    Ok(())
}

/// Publish the fixture with the paginated renderer after `edit` changes the
/// extra ontology's source.
async fn paginated_family(
    edit: impl FnOnce(String) -> String,
) -> Result<(
    tempfile::TempDir,
    grapharch::publication::renderers::registry::PublishOutcome,
)> {
    use grapharch::publication::renderers::registry::Publisher;
    let f = Fixture::new()?;
    let source = f.root.path().join("extra.ttl");
    std::fs::write(&source, edit(std::fs::read_to_string(&source)?))?;
    let settings = f.definitions.path().join("project.ttl");
    std::fs::write(
        &settings,
        std::fs::read_to_string(&settings)?.replace(
            "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer>",
            "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationPagesRenderer>",
        ),
    )?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    let outcome = Publisher::new(built.dataset.clone())
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?;
    Ok((output, outcome))
}

#[tokio::test]
async fn paginated_family_pages_use_an_authored_page_slug() -> Result<()> {
    use grapharch::publication::renderers::registry::PublishOutcome;
    let (_output, PublishOutcome::Published(p)) = paginated_family(|text| {
        format!(
            "{text}\n<https://example.org/extra#> \
             <https://ekgf.org/ontology/grapharch#pageSlug> \"more-terms\" ."
        )
    })
    .await?
    else {
        panic!("not published")
    };
    for route in ["core/index.html", "more-terms/index.html"] {
        assert!(
            p.manifest.files.iter().any(|file| file == route),
            "missing {route} in {:?}",
            p.manifest.files
        );
    }
    let home = std::fs::read_to_string(p.directory.join("index.html"))?;
    assert!(home.contains("href=\"more-terms/index.html\""));
    Ok(())
}

#[tokio::test]
async fn paginated_family_page_slug_collisions_name_both_ontologies()
-> Result<()> {
    let error = paginated_family(|text| {
        format!(
            "{text}\n<https://example.org/extra#> \
             <https://ekgf.org/ontology/grapharch#pageSlug> \"core\" ."
        )
    })
    .await
    .err()
    .expect("two pages cannot share one route");
    let message = format!("{error:#}");
    assert!(
        message.contains("core/") &&
            message.contains("https://example.org/core#") &&
            message.contains("https://example.org/extra#"),
        "{message}"
    );
    Ok(())
}

#[tokio::test]
async fn paginated_family_rejects_a_prefix_that_is_not_a_page_slug()
-> Result<()> {
    let error = paginated_family(|text| {
        text.replace("sh:prefix \"extra\"", "sh:prefix \"Extra\"")
    })
    .await
    .err()
    .expect("an uppercase prefix is not a page slug");
    let message = format!("{error:#}");
    assert!(
        message.contains("https://example.org/extra#") &&
            message.contains("\"Extra\"") &&
            message.contains("ga:pageSlug"),
        "{message}"
    );
    Ok(())
}

#[tokio::test]
async fn paginated_family_cli_reports_no_pdf_in_json() -> Result<()> {
    let f = Fixture::new()?;
    let settings = f.definitions.path().join("project.ttl");
    std::fs::write(
        &settings,
        std::fs::read_to_string(&settings)?.replace(
            "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer>",
            "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationPagesRenderer>",
        ),
    )?;
    let output = tempfile::tempdir()?;
    let result = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args([
            "publication",
            "build-family",
            "--edition",
            "default",
            "--source",
        ])
        .arg(f.root.path())
        .arg("--definitions")
        .arg(settings)
        .args([
            "--project",
            "urn:project",
            "--target",
            "urn:target",
            "--output-root",
        ])
        .arg(output.path())
        .arg("--json")
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&result.stdout)?;
    assert!(value["pdf_path"].is_null());
    assert!(
        std::path::Path::new(value["publication_path"].as_str().unwrap())
            .join("search-index.json")
            .is_file()
    );
    Ok(())
}

#[tokio::test]
async fn paginated_routing_never_treats_literal_prose_as_an_html_link()
-> Result<()> {
    use grapharch::publication::renderers::registry::Publisher;
    let f = Fixture::new()?;
    let source = f.root.path().join("core.ttl");
    std::fs::write(
        &source,
        std::fs::read_to_string(&source)?.replace(
            "A supplied definition.",
            r##"Literal text: href=\"#missing\"."##,
        ),
    )?;
    let settings = f.definitions.path().join("project.ttl");
    std::fs::write(
        &settings,
        std::fs::read_to_string(&settings)?.replace(
            "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer>",
            "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationPagesRenderer>",
        ),
    )?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    Publisher::new(built.dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?;
    Ok(())
}

fn bookshelf_fixture() -> Result<Fixture> {
    let f = Fixture::new()?;
    let path = f.root.path().join("core.ttl");
    let text = std::fs::read_to_string(&path)?;
    std::fs::write(path,format!("{text}\n@prefix ga:<https://ekgf.org/ontology/grapharch#> .\n@prefix dct:<http://purl.org/dc/terms/> .\n<urn:series> a ga:OntologyModule;rdfs:label \"Example series\"@en;dct:abstract \"Two module books.\"@en;ga:moduleMember <urn:book:core>,<urn:book:extra> .\n<urn:book:core> a ga:OntologyModule;rdfs:label \"Core book\"@en;ga:moduleMember <https://example.org/core#> .\n<urn:book:extra> a ga:OntologyModule;rdfs:label \"Extra book\"@en;ga:moduleMember <https://example.org/extra#> .\n<https://example.org/core#Term> rdfs:subClassOf <https://example.org/extra#Term> ."))?;
    let settings = f.definitions.path().join("project.ttl");
    std::fs::write(
        &settings,
        std::fs::read_to_string(&settings)?.replace(
            "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer>",
            "ga:renderer <https://ekgf.org/ontology/grapharch#BookshelfRenderer>",
        ),
    )?;
    Ok(f)
}

#[tokio::test]
async fn bookshelf_books_are_pinned_and_publish_with_child_workers_after_source_deletion()
-> Result<()> {
    use grapharch::publication::renderers::registry::{
        PublishOutcome,
        Publisher,
    };
    let f = bookshelf_fixture()?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    std::fs::remove_dir_all(f.root.path())?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let publisher = Publisher::new(restored.clone())
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .with_book_workers(
            std::path::PathBuf::from(env!("CARGO_BIN_EXE_grapharch")),
            2,
        )?;
    let PublishOutcome::Published(p) =
        publisher.render(&built.plan, output.path()).await?
    else {
        panic!("not published")
    };
    assert!(
        std::fs::read_to_string(p.directory.join("style.css"))?
            .contains(".book-grid{display:grid"),
        "bookshelf layout stylesheet is missing"
    );
    let books: serde_json::Value = serde_json::from_slice(&std::fs::read(
        p.directory.join("books.json"),
    )?)?;
    let books = books["books"].as_array().unwrap();
    assert_eq!(
        books.len(),
        2,
        "parent module is a series, not a duplicated giant book"
    );
    for book in books {
        let pdf = book["pdf"].as_str().expect("book PDF");
        assert!(std::fs::read(p.directory.join(pdf))?.starts_with(b"%PDF-"));
        let chapter = std::fs::read_to_string(
            p.directory.join(book["html"].as_str().unwrap()),
        )?;
        assert!(
            !chapter.contains("data-book-navigation"),
            "book TOC must use the normal static specification contents"
        );
        assert!(chapter.contains("Table of Contents"));
        let doc = scraper::Html::parse_document(&chapter);
        let toc = doc
            .select(&scraper::Selector::parse("#toc").unwrap())
            .next()
            .unwrap();
        assert!(
            toc.text().collect::<String>().contains("Classes"),
            "ontology sections must be present before JavaScript runs"
        );
        let typst = std::fs::read_to_string(
            p.directory.join(book["source"].as_str().unwrap()),
        )?;
        assert!(
            typst.contains("#outline(title: none, depth: 2)"),
            "book contents list chapters and sections by default"
        );
        if book["title"] == "Core book" {
            assert!(typst.contains("core term"));
            assert!(!typst.contains("#text(\"extra term\")"));
            assert!(
                !typst.contains("https://example.org/spec/section-"),
                "cross-book PDF links must not depend on the canonical \
                 thisVersion deployment"
            );
            let (_, rest) = typst.split_once("#link(\"./extra/").expect(
                "cross-book PDF links go to the corresponding HTML chapter",
            );
            let (route, _) = rest.split_once('#').unwrap();
            assert!(
                p.directory.join(format!("extra/{route}")).is_file(),
                "a cross-book link resolves beside the book PDF to a \
                 published chapter: extra/{route}"
            );
        }
    }
    let html = std::fs::read_to_string(p.directory.join("index.html"))?;
    assert!(html.contains("bookshelf"));
    assert!(!html.contains("Browse this family"));
    assert!(html.contains("Example series"));
    let mut rows = restored
        .select(format!(
            "SELECT ?book WHERE {{ {} }}",
            Dataset::logical_pattern(
                &built.plan.snapshot,
                &format!(
                    "{} <https://ekgf.org/ontology/grapharch#bookPlan> ?book",
                    built.plan.id
                ),
                0
            )
        ))
        .await?;
    let mut count = 0;
    while rows.next().await?.is_some() {
        count += 1;
    }
    assert_eq!(
        count, 2,
        "book boundaries are recorded in the resolved KG plan"
    );
    assert_eq!(p.manifest.books.len(), 2);
    let mut operations=restored.select(format!("PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT ?book WHERE {{ GRAPH <urn:grapharch:publications> {{ ?book a ga:BookPublication ; <http://purl.org/dc/terms/isPartOf> <urn:grapharch:publication:{}> ; ga:inputRevision <{}> }} }}",p.manifest.job,p.manifest.input_revision)).await?;
    let mut recorded = 0;
    while operations.next().await?.is_some() {
        recorded += 1;
    }
    assert_eq!(recorded, 2);
    // An unchanged render must reuse verified PDFs rather than start workers.
    let cached = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .with_book_workers(std::env::current_exe()?, 2)?;
    let PublishOutcome::Published(p) =
        cached.render(&built.plan, output.path()).await?
    else {
        panic!("not republished")
    };
    let reused: serde_json::Value = serde_json::from_slice(&std::fs::read(
        p.directory.join("books.json"),
    )?)?;
    assert!(
        reused["books"]
            .as_array()
            .unwrap()
            .iter()
            .all(|b| b["reused"] == true)
    );
    Ok(())
}

#[tokio::test]
async fn bookshelf_worker_errors_obey_failure_policy_and_do_not_advertise_missing_pdfs()
-> Result<()> {
    use grapharch::publication::{
        core::build_policy::BuildPolicy,
        renderers::registry::{PublishOutcome, Publisher},
    };
    let f = bookshelf_fixture()?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    let publisher = Publisher::new(built.dataset.clone())
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .with_book_workers(std::env::current_exe()?, 2)?;
    assert!(
        publisher
            .clone()
            .with_policy(BuildPolicy::FailFast)
            .render(&built.plan, output.path())
            .await
            .is_err()
    );
    assert!(!output.path().join("specification").exists());
    let PublishOutcome::Published(p) = publisher
        .with_policy(BuildPolicy::Lenient)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("not published")
    };
    assert_eq!(p.manifest.diagnostics.len(), 2);
    let books: serde_json::Value = serde_json::from_slice(&std::fs::read(
        p.directory.join("books.json"),
    )?)?;
    for book in books["books"].as_array().unwrap() {
        assert!(book["pdf"].is_null());
        assert_eq!(book["status"], "failed");
    }
    assert!(
        std::fs::read_to_string(p.directory.join("index.html"))?
            .contains("PDF generation failed")
    );
    Ok(())
}

#[tokio::test]
async fn bookshelf_parent_boundary_and_incremental_book_reuse() -> Result<()> {
    use grapharch::publication::renderers::registry::{
        PublishOutcome,
        Publisher,
    };
    let f = bookshelf_fixture()?;
    let dataset = Dataset::memory()?;
    let first = f.build(dataset.clone()).await?;
    let output = tempfile::tempdir()?;
    let publisher = Publisher::new(dataset.clone())
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .with_book_workers(
            std::path::PathBuf::from(env!("CARGO_BIN_EXE_grapharch")),
            2,
        )?;
    publisher.render(&first.plan, output.path()).await?;
    let path = f.root.path().join("core.ttl");
    std::fs::write(
        &path,
        std::fs::read_to_string(&path)?.replace(
            "A supplied definition.",
            "An updated core definition.",
        ),
    )?;
    let second = f.build(dataset.clone()).await?;
    let PublishOutcome::Published(p) =
        publisher.render(&second.plan, output.path()).await?
    else {
        panic!("not published")
    };
    let inventory: serde_json::Value = serde_json::from_slice(&std::fs::read(
        p.directory.join("books.json"),
    )?)?;
    for b in inventory["books"].as_array().unwrap() {
        assert_eq!(
            b["reused"],
            b["title"] == "Extra book",
            "only the changed book should compile again"
        );
    }
    std::fs::write(
        &path,
        format!(
            "{}\n<urn:series> ga:bookBoundary true .",
            std::fs::read_to_string(&path)?
        ),
    )?;
    let parent = f.build(dataset.clone()).await?;
    let PublishOutcome::Published(p) =
        publisher.render(&parent.plan, output.path()).await?
    else {
        panic!("not published")
    };
    let inventory: serde_json::Value = serde_json::from_slice(&std::fs::read(
        p.directory.join("books.json"),
    )?)?;
    let books = inventory["books"].as_array().unwrap();
    assert_eq!(books.len(), 1);
    assert_eq!(books[0]["title"], "Example series");
    let text = std::fs::read_to_string(
        p.directory.join(books[0]["source"].as_str().unwrap()),
    )?;
    assert!(text.contains("core term") && text.contains("extra term"));
    let chapter = std::fs::read_to_string(
        p.directory.join(books[0]["html"].as_str().unwrap()),
    )?;
    let doc = scraper::Html::parse_document(&chapter);
    let toc = doc
        .select(&scraper::Selector::parse("#toc").unwrap())
        .next()
        .unwrap();
    let text = toc.text().collect::<String>();
    assert!(
        text.contains("core term") && text.contains("extra term"),
        "normal TOC must include sections in all ontology chapters"
    );
    for link in toc.select(&scraper::Selector::parse("a[href]").unwrap()) {
        let href = link.value().attr("href").unwrap();
        let (route, anchor) = match href.split_once('#') {
            Some(parts) => parts,
            None => continue,
        };
        assert!(
            !route.is_empty(),
            "book TOC links must identify their ontology page"
        );
        let target = scraper::Html::parse_document(&std::fs::read_to_string(
            p.directory.join(published_file(
                books[0]["html"].as_str().unwrap(),
                route,
            )),
        )?);
        assert!(
            target
                .select(&scraper::Selector::parse("[id]").unwrap())
                .any(|e| e.value().id() == Some(anchor)),
            "TOC anchor missing: {href}"
        );
    }

    std::fs::write(
        &path,
        format!(
            "{}\n<urn:book:core> ga:bookBoundary true .",
            std::fs::read_to_string(&path)?
        ),
    )?;
    let error = f
        .build(dataset)
        .await
        .err()
        .expect("overlapping explicit boundaries must fail");
    assert!(format!("{error:#}").contains("boundaries overlap"));
    Ok(())
}

#[tokio::test]
async fn skos_taxonomy_is_documented_from_collected_kg_without_an_owl_ontology()
-> Result<()> {
    use grapharch::publication::renderers::registry::{
        PublishOutcome,
        Publisher,
    };
    let f = Fixture::new()?;
    f.configure(false)?;
    async_fs_io::write_bytes(f.root.path().join("core.ttl"), (r#"
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
<https://example.org/core#> a skos:ConceptScheme; skos:prefLabel "Business taxonomy"@en;
 skos:definition "A source-defined taxonomy."@en;
 sh:declare [sh:prefix "business";sh:namespace "https://example.org/core#"];
 skos:hasTopConcept <https://example.org/core#Product> .
<https://example.org/core#Product> a skos:Concept; skos:prefLabel "Product"@en;
 skos:prefLabel "Produit"@fr; skos:altLabel "Offering"@en;
 skos:definition "An offered product."@en; skos:inScheme <https://example.org/core#>;
 skos:narrower <https://example.org/core#DataProduct> .
<https://example.org/core#DataProduct> a skos:Concept; skos:prefLabel "Data product"@en;
 skos:definition "A supplied data product definition."@en;
 skos:broader <https://example.org/core#Product>; skos:inScheme <https://example.org/core#>;
 skos:exactMatch <https://external.example/concept> .
<https://example.org/core#Products> a skos:OrderedCollection;
 skos:prefLabel "Product collection"@en;skos:definition "An ordered product collection."@en;
 skos:memberList (<https://example.org/core#Product> <https://example.org/core#DataProduct>) .

"#).as_ref()).await?;
    async_fs_io::write_bytes(f.root.path().join("concepts.ttl"), (r#"@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
<https://other.example/ExternalNamespace> a skos:Concept; skos:prefLabel "Cross namespace concept"@en;
 skos:definition "A concept explicitly assigned to this scheme."@en; skos:inScheme <https://example.org/core#> ."#).as_ref()).await?;
    let built = f.build(Dataset::memory()?).await?;
    assert_eq!(built.term_count, 4);
    let output = tempfile::tempdir()?;
    let archive = output.path().join("taxonomy.nq");
    built.dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(f.root.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(p) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("not published")
    };
    let html =
        tokio::fs::read_to_string(p.directory.join("index.html")).await?;
    let doc = scraper::Html::parse_document(&html);
    let text = doc.root_element().text().collect::<String>();
    for expected in [
        "Business taxonomy",
        "A source-defined taxonomy.",
        "Cross namespace concept",
        "Concepts",
        "Collections",
        "Product collection",
        "Offering",
        "skos:broader",
        "skos:narrower",
        "skos:inScheme",
        "skos:memberList",
        "skos:exactMatch",
    ] {
        assert!(
            text.contains(expected),
            "missing SKOS documentation: {expected}"
        );
    }
    assert!(!text.contains("Missing source label"));
    assert!(p.pdf().expect("published PDF edition").is_file());
    Ok(())
}

#[tokio::test]
async fn skos_concepts_inside_an_owl_vocabulary_use_preferred_labels_and_sections()
-> Result<()> {
    use grapharch::publication::renderers::registry::{
        PublishOutcome,
        Publisher,
    };
    let f = Fixture::new()?;
    f.configure(false)?;
    let path = f.root.path().join("core.ttl");
    let source = tokio::fs::read_to_string(&path).await?;
    async_fs_io::write_bytes(&path, (format!(r#"{source}
@prefix skos:<http://www.w3.org/2004/02/skos/core#> .
<https://example.org/core#Scheme> a skos:ConceptScheme;skos:prefLabel "Embedded scheme"@en;skos:definition "An embedded scheme."@en .
<https://example.org/core#Concept> a skos:Concept, owl:NamedIndividual;
 rdfs:label "Legacy display label"@en;skos:prefLabel "Preferred concept"@en;
 skos:definition "A concept in an OWL vocabulary."@en;skos:inScheme <https://example.org/core#Scheme> .
"#)).as_ref()).await?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(p) = Publisher::new(built.dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("not published")
    };
    let html =
        tokio::fs::read_to_string(p.directory.join("index.html")).await?;
    let doc = scraper::Html::parse_document(&html);
    let headings = doc
        .select(&scraper::Selector::parse("main h3,main h4,main h5").unwrap())
        .map(|h| h.text().collect::<String>())
        .collect::<Vec<_>>();
    assert!(headings.iter().any(|h| h.ends_with("Concept Schemes§")));
    assert!(!headings.iter().any(|h| h.ends_with("Concepts§")));
    assert!(headings.iter().any(|h| h.ends_with("Preferred concept§")));
    assert!(!headings.iter().any(|h| h.contains("Legacy display label")));
    async_fs_io::write_bytes(
        &path, (format!(
            "{}\n<https://example.org/core#Concept> skos:prefLabel \
             \"Ambiguous name\"@en . <https://example.org/core#Scheme> skos:prefLabel \"Alternate scheme name\"@en .",
            tokio::fs::read_to_string(&path).await?
        )).as_ref())
    .await?;
    let reviewed = f.build(Dataset::memory()?).await?;
    let review_output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) =
        Publisher::new(reviewed.dataset)
            .with_edition(
                grapharch::publication::core::pdf_name::Edition::Default,
            )
            .render(&reviewed.plan, review_output.path())
            .await?
    else {
        panic!("publication required")
    };
    assert!(
        publication.manifest.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "competing-source-annotations"
        })
    );
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(
        html.contains("Ambiguous name") && html.contains("Preferred concept")
    );
    assert!(html.contains("Quality issues"));
    Ok(())
}

#[tokio::test]
async fn standalone_skos_scheme_can_be_a_bookshelf_book() -> Result<()> {
    use grapharch::publication::renderers::registry::{
        PublishOutcome,
        Publisher,
    };
    let f = Fixture::new()?;
    f.configure(false)?;
    let path = f.root.path().join("core.ttl");
    let source = tokio::fs::read_to_string(&path)
        .await?
        .replace(
            "owl:Ontology",
            "<http://www.w3.org/2004/02/skos/core#ConceptScheme>",
        )
        .replace(
            "owl:Class",
            "<http://www.w3.org/2004/02/skos/core#Concept>",
        );
    async_fs_io::write_bytes(path, (source).as_ref()).await?;
    let config = f.definitions.path().join("project.ttl");
    let definitions = tokio::fs::read_to_string(&config).await?.replace(
        "ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer>",
        "ga:renderer <https://ekgf.org/ontology/grapharch#BookshelfRenderer>",
    );
    async_fs_io::write_bytes(config, (definitions).as_ref()).await?;
    let built = f.build(Dataset::memory()?).await?;
    let output = tempfile::tempdir()?;
    let publisher = Publisher::new(built.dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .with_book_workers(
            std::path::PathBuf::from(env!("CARGO_BIN_EXE_grapharch")),
            1,
        )?;
    let PublishOutcome::Published(p) =
        publisher.render(&built.plan, output.path()).await?
    else {
        panic!("not published")
    };
    assert_eq!(p.manifest.books.len(), 1);
    let book = &p.manifest.books[0];
    assert!(
        p.directory
            .join(book.pdf.as_ref().expect("taxonomy PDF"))
            .is_file()
    );
    let html = tokio::fs::read_to_string(p.directory.join(&book.html)).await?;
    assert!(html.contains("Concept scheme IRI / Namespace"));
    assert!(html.contains("Concepts"));
    Ok(())
}
