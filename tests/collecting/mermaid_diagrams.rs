use {
    crate::definitions,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
};

#[tokio::test]
async fn a_documented_mermaid_fragment_is_shared_by_specification_html_and_pdf()
-> anyhow::Result<()> {
    use {
        grapharch_collectors_rdf::RdfFile,
        grapharch_core::{
            Collector,
            documentor::Documentor,
            file_identity::testing::graph_writer,
        },
        grapharch_documentors_diagram::MermaidDocumentor,
        grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    };
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    let definitions = definitions::set_property(
        include_str!("../../examples/specification/project.ttl"),
        "urn:specification:intro-body",
        "https://ekgf.org/ontology/grapharch#body",
        definitions::literal(
            "## Pipeline\n\n```mermaid\nflowchart LR\n A[Collect] --> \
             B[Publish]\n```\n",
        ),
    )
    .await?;
    async_fs_io::write_bytes(&path, (definitions).as_ref()).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 4 * 1024 * 1024)?;
    RdfFile::new(
        "urn:specification:project",
        "urn:specification:collector",
        path.clone(),
    )?
    .collect(&writer)
    .await?;
    MermaidDocumentor::new(
        dataset.clone(),
        dataset.snapshot_for("urn:specification:project").await?,
        "urn:specification:project",
    )?
    .document(&writer)
    .await?;
    let revision = Assembler::new(dataset.clone())
        .assemble("urn:specification:project")
        .await?;
    let plan = TargetPlanner::new(dataset.clone(), revision)
        .resolve(
            "urn:specification:project",
            &oxrdf::NamedNode::new("urn:specification:target")?,
            &writer,
        )
        .await?;
    drop(writer);
    worker.await??;
    let out = tempfile::tempdir()?;
    let archive = out.path().join("graph.nq");
    dataset.export(archive.clone()).await?;
    async_fs_io::remove_file(path).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plan, out.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(html.contains("alt=\"Documentation diagram\""));
    let typst = tokio::fs::read_to_string(publication.typst_source()).await?;
    assert!(typst.contains("#image(\"assets/image-"));
    assert!(
        tokio::fs::read(publication.pdf().expect("published PDF edition"))
            .await?
            .starts_with(b"%PDF-")
    );
    Ok(())
}

const DEFINITIONS: &str = r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix dct:<http://purl.org/dc/terms/> .
<urn:diagram:project> a ga:Project ; dct:title "Diagrams" ; ga:scope <urn:diagram:scope> ; ga:target <urn:diagram:site> .
<urn:diagram:scope> a ga:Scope .
<urn:diagram:profile> a ga:Profile .
<urn:diagram:site> a ga:Target ; dct:title "Diagrams" ; ga:scope <urn:diagram:scope> ; ga:profile <urn:diagram:profile> ; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer> ; ga:destination "site" .
"#;

#[tokio::test]
async fn malformed_or_unsafe_mermaid_is_kept_as_source_with_an_issue()
-> anyhow::Result<()> {
    for code in [
        "flowchart LR\n A[unclosed",
        "flowchart LR\n A[\"Unclosed] --> B[\"Closed\"]\n C --> D",
        "flowchart LR\n A -->|one| B -->|two| C",
        "flowchart LR\n A --> B\n click A \"https://example.org\"",
    ] {
        let source = tempfile::tempdir()?;
        async_fs_io::write_bytes(
            source.path().join("project.ttl"),
            (DEFINITIONS).as_ref(),
        )
        .await?;
        async_fs_io::write_bytes(
            source.path().join("index.md"),
            (format!(
                "---\ntitle: Diagram\ngrapharch:\n  subject: \
                 urn:diagram:architecture\n---\n# \
                 Diagram\n\n```mermaid\n{code}\n```\n"
            ))
            .as_ref(),
        )
        .await?;
        let built = website::collect(
            source.path(),
            &source.path().join("project.ttl"),
            "urn:diagram:project",
            "urn:diagram:site",
            2,
        )
        .await?;
        assert!(
            undrawn(&built.dataset).await?.is_some_and(|issue| {
                issue["file"].to_string().contains("index.md") &&
                    issue["line"].to_string().contains("\"8\"")
            }),
            "the issue names the file and the line of {code}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn unsupported_mermaid_kinds_are_kept_as_source_with_an_issue()
-> anyhow::Result<()> {
    let source = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        source.path().join("project.ttl"),
        (DEFINITIONS).as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("---\ntitle: Diagram\ngrapharch:\n  subject: \
          urn:diagram:architecture\n---\n# \
          Diagram\n\n```mermaid\nsequenceDiagram\n Alice->>Bob: Hello\n```\n")
            .as_ref(),
    )
    .await?;
    let built = website::collect(
        source.path(),
        &source.path().join("project.ttl"),
        "urn:diagram:project",
        "urn:diagram:site",
        2,
    )
    .await?;
    assert!(
        undrawn(&built.dataset).await?.is_some(),
        "the issue is recorded"
    );
    Ok(())
}

/// The place of a diagram that is shown as its source.
async fn undrawn(
    dataset: &Dataset,
) -> anyhow::Result<Option<oxigraph::sparql::QuerySolution>> {
    dataset
        .select(
            "PREFIX ga: <https://ekgf.org/ontology/grapharch#> SELECT ?file \
             ?line WHERE { GRAPH ?g { ?d \
             <http://www.w3.org/ns/shacl#sourceConstraintComponent> \
             ga:UnsupportedMermaidDiagram ; ga:sourceFile ?file ; \
             ga:sourceLine ?line } } LIMIT 1"
                .into(),
        )
        .await?
        .next()
        .await
}

#[tokio::test]
async fn removing_a_fence_retires_its_generated_assets_and_references()
-> anyhow::Result<()> {
    use {
        grapharch_collectors_markdown::MarkdownFile,
        grapharch_core::{
            Collector,
            documentor::Documentor,
            file_identity::testing::graph_writer,
            view::RevisionView,
        },
        grapharch_documentors_diagram::MermaidDocumentor,
    };
    let source = tempfile::tempdir()?;
    let path = source.path().join("index.md");
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 4 * 1024 * 1024)?;
    let collector = MarkdownFile::new(
        "urn:diagram:project",
        "urn:diagram:collector",
        path.clone(),
    )?;
    async_fs_io::write_bytes(
        &path,
        ("# Pipeline\n\n```mermaid\nflowchart LR\n A --> B\n```\n").as_ref(),
    )
    .await?;
    collector.collect(&writer).await?;
    MermaidDocumentor::new(
        dataset.clone(),
        dataset.snapshot_for("urn:diagram:project").await?,
        "urn:diagram:project",
    )?
    .document(&writer)
    .await?;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for("urn:diagram:project").await?,
    );
    assert!(
        view.objects(&collector.fragment_id(), "asset")
            .await?
            .next()
            .await?
            .is_some()
    );
    async_fs_io::write_bytes(&path, ("# Pipeline\n\nNo diagram.\n").as_ref())
        .await?;
    collector.collect(&writer).await?;
    MermaidDocumentor::new(
        dataset.clone(),
        dataset.snapshot_for("urn:diagram:project").await?,
        "urn:diagram:project",
    )?
    .document(&writer)
    .await?;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for("urn:diagram:project").await?,
    );
    assert!(
        view.objects(&collector.fragment_id(), "asset")
            .await?
            .next()
            .await?
            .is_none()
    );
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn mermaid_becomes_a_retained_svg_and_renders_without_original_sources()
-> anyhow::Result<()> {
    let source = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        source.path().join("project.ttl"),
        (DEFINITIONS).as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("---\ntitle: Architecture\ngrapharch:\n  subject: \
          urn:diagram:architecture\n---\n# \
          Architecture\n\n```mermaid\nflowchart LR\n C[Collect] --> \
          D[(Dataset)]\n D --> R[Render]\n```\n")
            .as_ref(),
    )
    .await?;
    let built = website::collect(
        source.path(),
        &source.path().join("project.ttl"),
        "urn:diagram:project",
        "urn:diagram:site",
        2,
    )
    .await?;
    let out = tempfile::tempdir()?;
    let archive = out.path().join("graph.nq");
    built.dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(source.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, out.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(!html.contains("language-mermaid"));
    let document = scraper::Html::parse_document(&html);
    let selector = scraper::Selector::parse("article img").unwrap();
    let image = document
        .select(&selector)
        .next()
        .expect("diagram must be an image");
    let svg = tokio::fs::read_to_string(
        publication
            .directory
            .join(image.value().attr("src").unwrap()),
    )
    .await?;
    assert!(
        svg.contains("<svg") &&
            svg.contains("Collect") &&
            svg.contains("Dataset")
    );
    assert!(!svg.contains("<script") && !svg.contains("foreignObject"));
    Ok(())
}

#[tokio::test]
async fn state_diagram_semantics_survive_source_removal_and_kg_restore()
-> anyhow::Result<()> {
    // Flat state/guard/disposition syntax from status-machina docs/diagrams.md
    // at 312308816362819abd96fe98a0ddd16d680ebe95 (MIT OR Apache-2.0).
    let source = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        source.path().join("project.ttl"),
        (DEFINITIONS).as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"), (r#"---
title: Retry states
grapharch:
  subject: urn:diagram:retry
---
# Retry states

```mermaid
stateDiagram-v2
    state "Waiting" as s0
    state "Done" as s1
    [*] --> s0
    s1 --> [*]
    s0 --> s1 : AcceptCompletion / Completed (external)
    s0 --> s0 : Retry / RetryDue [guard: AttemptCurrent] (internal)
    s1 --> s1 : disposition: IgnoreDuplicate / Completed [guard: AlreadyAccepted]
```
"#).as_ref())
    .await?;
    let built = website::collect(
        source.path(),
        &source.path().join("project.ttl"),
        "urn:diagram:project",
        "urn:diagram:site",
        2,
    )
    .await?;
    let out = tempfile::tempdir()?;
    let archive = out.path().join("states.nq");
    built.dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(source.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, out.path())
        .await?
    else {
        panic!("state publication required")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(!html.contains("language-mermaid"));
    let document = scraper::Html::parse_document(&html);
    let image = document
        .select(&scraper::Selector::parse("article img").unwrap())
        .next()
        .expect("state diagram must render as an image");
    let svg = tokio::fs::read_to_string(
        publication
            .directory
            .join(image.value().attr("src").unwrap()),
    )
    .await?;
    for label in [
        "Waiting",
        "Done",
        "AcceptCompletion",
        "RetryDue",
        "AttemptCurrent",
        "IgnoreDuplicate",
        "AlreadyAccepted",
        "external",
        "internal",
        "disposition:",
    ] {
        assert!(
            svg.contains(label),
            "state semantics missing: {label}"
        );
    }
    let svg_document = scraper::Html::parse_fragment(&svg);
    assert_eq!(
        svg_document
            .select(&scraper::Selector::parse("circle").unwrap())
            .count(),
        3,
        "initial marker plus double-circle final marker"
    );
    assert!(!svg.contains("<script") && !svg.contains("foreignObject"));
    Ok(())
}
