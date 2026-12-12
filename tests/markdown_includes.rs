use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        collectors::markdown::MarkdownFile,
        core::{Collector, dataset::Dataset, writer::GraphWriter},
        planner::{assembly::Assembler, plan::TargetPlanner},
        renderers::registry::{PublishOutcome, Publisher},
    },
    oxrdf::NamedNode,
};
#[tokio::test]
async fn included_prose_and_badges_are_retained_with_dependencies() -> Result<()>
{
    let input = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::create_dir(input.path().join("_parts")).await?;
    async_fs_io::write_bytes(
        input.path().join("_parts/summary.md"),
        ("ignored\n<!--start-->\nIncluded **prose** and a \
          [detail](../detail.md).\n<!--end-->\nignored end")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        input.path().join("_parts/nested.md"),
        ("--8<-- \"_parts/summary.md\"\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        input.path().join("index.md"),
        (r#"---
title: Example
permalink: /
---
# <span class="objective-badge" data-letter="3"></span> Example

{% include-markdown "_parts/summary.md" start="<!--start-->" end="<!--end-->" %}
"#)
        .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        input.path().join("detail.md"),
        ("---\ntitle: Detail\nletter_prefix: A\ngrapharch:\n  fragment: \
          urn:detail\n---\n# Detail\n\nA detail.")
            .as_ref(),
    )
    .await?;
    let config = input.path().join("project.ttl");
    async_fs_io::write_bytes(&config, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:p> a ga:Project;ga:target <urn:t>,<urn:pdf>. <urn:s> a ga:Scope. <urn:f> a ga:Profile. <urn:t> a ga:Target;ga:scope <urn:s>;ga:profile <urn:f>;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "site". <urn:grapharch:example-authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en ; <https://ekgf.org/ontology/grapharch#slug> "example" . <urn:pdf> a ga:Target;ga:scope <urn:ps>;ga:profile <urn:pf>;ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "pdf" ; <https://ekgf.org/ontology/grapharch#publisher> <urn:grapharch:example-authority>;ga:destination "pdf". <urn:ps> a ga:Scope;ga:include <urn:detail>. <urn:pf> a ga:Profile;ga:placement <urn:placement>. <urn:placement> a ga:Placement;ga:component <urn:component>;ga:order 1. <urn:component> a ga:Component;ga:fragment <urn:detail>."#).as_ref()).await?;
    let built =
        website::collect(input.path(), &config, "urn:p", "urn:t", 2).await?;
    let (writer, worker) =
        GraphWriter::spawn(built.dataset.clone(), 4, 1024 * 1024)?;
    let revision = Assembler::new(built.dataset.clone())
        .assemble("urn:p")
        .await?;
    let pdf_plan = TargetPlanner::new(built.dataset.clone(), revision)
        .resolve("urn:p", &NamedNode::new("urn:pdf")?, &writer)
        .await?;
    drop(writer);
    worker.await??;
    let archive = output.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    let graph = tokio::fs::read_to_string(&archive).await?;
    assert!(graph.contains("wasDerivedFrom"));
    assert!(graph.contains("summary.md"));
    assert!(
        graph.contains("ignored end"),
        "full included source provenance must be retained"
    );
    async_fs_io::remove_dir_all(input.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(result) = Publisher::new(restored.clone())
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("publication failed")
    };
    let html =
        tokio::fs::read_to_string(result.directory.join("index.html")).await?;
    assert!(html.contains("Included <strong>prose</strong>"));
    assert!(html.contains("href=\"detail/\""));
    assert!(!html.contains("ignored end"));
    assert!(html.contains("class=\"identifier-badge\""));
    assert!(html.contains("id=\"example\""));
    let detail =
        tokio::fs::read_to_string(result.directory.join("detail/index.html"))
            .await?;
    assert!(detail.contains("class=\"identifier-badge\""));
    assert!(detail.contains("id=\"detail\""));
    let PublishOutcome::Published(pdf) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&pdf_plan, output.path())
        .await?
    else {
        panic!("PDF failed")
    };
    assert!(pdf.pdf().expect("published PDF edition").exists());
    if std::env::var_os("GRAPHARCH_INCLUDE_PREVIEW").is_some() {
        let destination = std::path::Path::new("output/markdown-includes");
        async_fs_io::ensure_dir(destination).await?;
        async_fs_io::copy(
            pdf.pdf().expect("published PDF edition"),
            destination.join("document.pdf"),
        )
        .await?;
        async_fs_io::write_bytes(
            destination.join("index.html"),
            (html).as_ref(),
        )
        .await?;
    }
    Ok(())
}
#[tokio::test]
async fn includes_fail_on_cycles_and_root_escape() -> Result<()> {
    for directive in ["--8<-- \"index.md\"", "--8<-- \"../outside.md\""] {
        let root = tempfile::tempdir()?;
        let source = root.path().join("index.md");
        async_fs_io::write_bytes(
            &source,
            (format!("---\ntitle: Safety\n---\n{directive}")).as_ref(),
        )
        .await?;
        let dataset = Dataset::memory()?;
        let (writer, worker) = GraphWriter::spawn(dataset, 4, 1024 * 1024)?;
        let result = MarkdownFile::in_site(
            "urn:p",
            "urn:c",
            root.path().to_path_buf(),
            source,
        )?
        .collect(&writer)
        .await;
        let error = format!("{:#}", result.unwrap_err());
        assert!(
            error.contains("include cycle") || error.contains("explicit root"),
            "{error}"
        );
        drop(writer);
        worker.await??;
    }
    Ok(())
}

#[tokio::test]
async fn nested_includes_use_explicit_roots_and_track_unselected_source_changes()
-> Result<()> {
    let root = tempfile::tempdir()?;
    let docs = root.path().join("docs");
    async_fs_io::create_dir(&docs).await?;
    let path = docs.join("index.md");
    async_fs_io::write_bytes(
        &path,
        ("---\ntitle: Root\n---\n# Root\n--8<-- \"nested.md\"\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        docs.join("nested.md"),
        ("{% include-markdown \"shared.md\" start=\"START\" end=\"END\" %}")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.path().join("shared.md"),
        ("beforeSTARTretainedENDafter").as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
    let collector = MarkdownFile::in_site("urn:p", "urn:c", docs, path)?
        .with_include_roots(vec![root.path().to_path_buf()])?;
    collector.collect(&writer).await?;
    let archive = root.path().join("before.nq");
    dataset.export(archive.clone()).await?;
    let before = tokio::fs::read_to_string(&archive).await?;
    assert!(before.contains("retained"));
    async_fs_io::write_bytes(
        root.path().join("shared.md"),
        ("changedSTARTretainedENDafter").as_ref(),
    )
    .await?;
    collector.collect(&writer).await?;
    dataset.export(archive.clone()).await?;
    let after = tokio::fs::read_to_string(archive).await?;
    assert_ne!(
        before, after,
        "unselected source edits must update provenance"
    );
    assert!(after.contains("changedSTART"));
    drop(writer);
    worker.await??;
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
