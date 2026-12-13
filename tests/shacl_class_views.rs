use {
    anyhow::Result,
    grapharch::publication::{
        collectors::rdf::RdfFile,
        core::{
            Collector,
            dataset::Dataset,
            documentor::Documentor,
            view::RevisionView,
            writer::GraphWriter,
        },
        documentors::vocabulary::AnnotatedTermDocumentor,
        planner::{assembly::Assembler, plan::TargetPlanner},
        renderers::registry::{PublishOutcome, Publisher},
    },
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, HashSet},
        sync::Arc,
    },
};

#[tokio::test]
async fn actual_schedule_shape_survives_export_and_renders_html_and_pdf()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
    let class = "https://ekgf.org/dprod/spec/develop/Schedule";
    let shape =
        "https://ekgf.org/dprod/spec/develop/contracts/shapes/ScheduleShape";
    let path = source.path().join("schedule.ttl");
    async_fs_io::write_bytes(
        &path,
        (format!(
            "{}\n<{class}> a <http://www.w3.org/2002/07/owl#Class> .",
            include_str!("fixtures/shacl-sparql/dprod-schedule.ttl")
        ))
        .as_ref(),
    )
    .await?;
    RdfFile::new("urn:validation:p", "urn:validation:source", path)?
        .collect(&writer)
        .await?;
    let prefixes = Arc::new(BTreeMap::from([
        (
            "https://ekgf.org/dprod/spec/develop/".into(),
            "dprod".into(),
        ),
        (
            "https://ekgf.org/dprod/spec/develop/contracts/shapes/".into(),
            "shapes".into(),
        ),
        ("http://purl.org/dc/terms/".into(), "dct".into()),
        ("http://www.w3.org/ns/shacl#".into(), "sh".into()),
    ]));
    let snapshot = dataset.snapshot_for("urn:validation:p").await?;
    let class_doc = AnnotatedTermDocumentor::new(
        dataset.clone(),
        snapshot.clone(),
        "urn:validation:p",
        NamedNode::new(class)?,
        "en",
        prefixes.clone(),
        Arc::new(HashSet::new()),
    )?
    .with_source_annotations();
    let shape_doc = AnnotatedTermDocumentor::new(
        dataset.clone(),
        snapshot,
        "urn:validation:p",
        NamedNode::new(shape)?,
        "en",
        prefixes,
        Arc::new(HashSet::new()),
    )?
    .with_source_annotations();
    async_fs_io::remove_dir_all(source.path()).await?;
    class_doc.document(&writer).await?;
    shape_doc.document(&writer).await?;
    let config = output.path().join("project.ttl");
    async_fs_io::write_bytes(&config, (format!(r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#>.
<urn:validation:p> a ga:Project;ga:target <urn:validation:html>,<urn:validation:pdf>.
<urn:validation:html> a ga:Target;ga:renderer <https://ekgf.org/ontology/grapharch#HtmlRenderer>;ga:destination "html";ga:scope <urn:validation:s>;ga:profile <urn:validation:f>.
<urn:validation:pdf> a ga:Target;ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "pdf" ; <https://ekgf.org/ontology/grapharch#publisher> <urn:grapharch:example-authority>;ga:destination "pdf";ga:scope <urn:validation:s>;ga:profile <urn:validation:f>.
<urn:grapharch:example-authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en ; <https://ekgf.org/ontology/grapharch#slug> "example" .
<urn:validation:s> a ga:Scope;ga:include <{class}>,<{shape}>.
<urn:validation:f> a ga:Profile;ga:placement <urn:validation:a>,<urn:validation:b>.
<urn:validation:a> a ga:Placement;ga:component <urn:validation:ca>;ga:order 0.
<urn:validation:b> a ga:Placement;ga:component <urn:validation:cb>;ga:order 1.
<urn:validation:ca> a ga:Component;ga:fragment {}.
<urn:validation:cb> a ga:Component;ga:fragment {}.
"#, class_doc.fragment_id(), shape_doc.fragment_id())).as_ref()).await?;
    RdfFile::new(
        "urn:validation:p",
        "urn:validation:config",
        config.clone(),
    )?
    .collect(&writer)
    .await?;
    let revision = Assembler::new(dataset.clone())
        .assemble("urn:validation:p")
        .await?;
    let planner = TargetPlanner::new(dataset.clone(), revision);
    let html = planner
        .resolve(
            "urn:validation:p",
            &NamedNode::new("urn:validation:html")?,
            &writer,
        )
        .await?;
    let pdf = planner
        .resolve(
            "urn:validation:p",
            &NamedNode::new("urn:validation:pdf")?,
            &writer,
        )
        .await?;
    drop(writer);
    worker.await??;
    let archive = output.path().join("documentation.nq");
    dataset.export(archive.clone()).await?;
    async_fs_io::remove_file(config).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(html) = Publisher::new(restored.clone())
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&html, output.path())
        .await?
    else {
        panic!("HTML not published")
    };
    let text =
        tokio::fs::read_to_string(html.directory.join("index.html")).await?;
    assert!(
        text.contains("shapes:ScheduleShape") && text.contains("sh:sparql")
    );
    let parsed = scraper::Html::parse_document(&text);
    assert_eq!(
        parsed
            .select(
                &scraper::Selector::parse(
                    ".owl-relationships, .owl-constraint-table, \
                     table.shacl-properties, .shacl-validation-diagram"
                )
                .unwrap()
            )
            .count(),
        0
    );
    assert!(
        !text.contains("Constraint details") &&
            !text.contains("Relationships as text")
    );
    assert!(
        parsed
            .select(&scraper::Selector::parse("svg desc").unwrap())
            .next()
            .is_some()
    );
    let PublishOutcome::Published(pdf) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&pdf, output.path())
        .await?
    else {
        panic!("PDF not published")
    };
    let typst = tokio::fs::read_to_string(pdf.typst_source()).await?;
    assert!(
        !typst.contains("Relationships as text") &&
            !typst.contains("Constraint details") &&
            !typst.contains("#par[SHACL constraints")
    );
    assert!(typst.contains("ScheduleShape") && typst.contains("sh:sparql"));
    if std::env::var_os("GRAPHARCH_SHACL_VIEW_PREVIEW").is_some() {
        async_fs_io::ensure_dir("output/shacl-class-view").await?;
        async_fs_io::copy(
            pdf.pdf().expect("published PDF edition"),
            "output/shacl-class-view/document.pdf",
        )
        .await?;
        async_fs_io::write_bytes(
            "output/shacl-class-view/index.html",
            (text).as_ref(),
        )
        .await?;
        async_fs_io::copy(
            html.directory.join("style.css"),
            "output/shacl-class-view/style.css",
        )
        .await?;
    }
    Ok(())
}

async fn view(source: &str) -> Result<String> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("source.ttl");
    async_fs_io::write_bytes(
        &path,
        (format!(
            r#"
@prefix ex: <https://example.org/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
ex:Core a owl:Class .
{source}
"#
        ))
        .as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new(
        "urn:shacl:project",
        "urn:shacl:source",
        path.clone(),
    )?
    .collect(&writer)
    .await?;
    async_fs_io::remove_file(path).await?;
    let documentor = AnnotatedTermDocumentor::new(
        dataset.clone(),
        dataset.snapshot_for("urn:shacl:project").await?,
        "urn:shacl:project",
        NamedNode::new("https://example.org/Core")?,
        "en",
        Arc::new(BTreeMap::from([(
            "https://example.org/".into(),
            "ex".into(),
        )])),
        Arc::new(HashSet::new()),
    )?
    .with_source_annotations();
    documentor.document(&writer).await?;
    let body = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for("urn:shacl:project").await?,
    )
    .text(&documentor.fragment_id(), "body")
    .await?;
    drop(writer);
    worker.await??;
    Ok(body)
}

#[tokio::test]
async fn exact_named_shapes_remain_distinct_and_keep_repeated_paths()
-> Result<()> {
    let body = view(r#"
ex:First a sh:NodeShape; sh:targetClass ex:Core; sh:closed true;
 sh:property [sh:path ex:name; sh:minCount 1; sh:maxCount 1; sh:datatype xsd:string],
 [sh:path ex:name; sh:minCount 2; sh:maxCount 1; sh:nodeKind sh:Literal].
ex:Second a sh:NodeShape; sh:targetClass ex:Core; sh:property [sh:path ex:owner; sh:class ex:Person], [sh:path ex:invalid; sh:minCount "2"; sh:maxCount "1"].
ex:Unselected a sh:NodeShape; sh:targetClass ex:Other.
ex:Untyped sh:targetClass ex:Core.
ex:WrongType a sh:PropertyShape; sh:targetClass ex:Core.
"#).await?;
    assert!(!body.contains("## SHACL") && !body.contains("Constraint details"));
    assert!(body.contains("ex:First") && body.contains("ex:Second"));
    assert!(
        !body.contains("ex:Unselected") &&
            !body.contains("ex:Untyped") &&
            !body.contains("ex:WrongType")
    );
    assert!(!body.contains("| [ex:name]"));
    assert!(body.contains("\"omitted\":1"));
    Ok(())
}

#[tokio::test]
async fn complex_constraints_are_references_not_invented_multiplicities()
-> Result<()> {
    let body = view(r#"
ex:Complex a sh:NodeShape; sh:targetClass ex:Core; sh:sparql [sh:select "SELECT $this WHERE {}"];
 sh:property [sh:path [sh:inversePath ex:owner]; sh:minCount 1],
 [sh:path ex:friend; sh:qualifiedValueShape [sh:class ex:Person]; sh:qualifiedMinCount 2].
"#).await?;
    assert!(body.contains("ex:Complex") && body.contains("\"omitted\":2"));
    assert!(!body.contains("2..*") && !body.contains("0..*"));
    assert!(
        !body.contains("Constraint details") &&
            !body.contains("Full shape definition")
    );
    Ok(())
}

#[tokio::test]
async fn property_summary_separates_long_prose_from_compact_constraints()
-> Result<()> {
    let body = view(r#"
ex:ContractShape a sh:NodeShape; sh:targetClass ex:Core;
 sh:property [sh:path ex:contractLifecycleStatus; sh:class ex:Concept;
 sh:minCount 0; sh:maxCount 1; sh:name "Lifecycle status";
 sh:description "Long authored explanation belongs outside a narrow summary cell.";
 sh:message "The status, when supplied, must be a concept."] .
"#).await?;
    assert!(
        !body.contains("| Property |") && !body.contains("Constraint details")
    );
    assert!(body.contains("0..1") && body.contains("ex:Concept"));
    assert!(body.contains(
        "Long authored explanation belongs outside a narrow summary cell."
    ));
    assert!(body.contains("The status, when supplied, must be a concept."));
    Ok(())
}
