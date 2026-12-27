//! A Fletcher diagram collected from a repository documents into an SVG that
//! the website and the PDF of a restored graph publish.
use {
    anyhow::{Context, Result},
    grapharch::registry::{
        collectors::configured,
        renderers::{PublishOutcome, Publisher},
    },
    grapharch_collector_support::diagram_bindings,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::{Dataset, identity},
        documentor::Documentor,
        file_identity::testing::graph_writer,
        view::RevisionView,
    },
    grapharch_documentors_diagram::FletcherDocumentor,
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
    std::path::Path,
};

const REAL_DIAGRAM: &str = r#"#import "@preview/fletcher:0.6.0": diagram, node, edge
#diagram(
  node((0, 0), [Source]),
  edge("-|>"),
  node((1, 0), [GraphArch]),
)
"#;

#[tokio::test]
async fn fletcher_pipeline_publishes_html_and_pdf_from_restored_graph()
-> Result<()> {
    let packages = tempfile::tempdir()?;
    for (name, version) in [
        ("fletcher", "0.6.0"),
        ("cetz", "0.5.3"),
        ("oxifmt", "1.0.0"),
    ] {
        async_fs_io::ensure_dir(
            packages.path().join("preview").join(name).join(version),
        )
        .await?;
    }
    let fixture = packages.path().join("preview/fletcher/0.6.0");
    async_fs_io::write_bytes(
        fixture.join("typst.toml"),
        ("[package]\nname = \"fletcher\"\nversion = \"0.6.0\"\nentrypoint = \
          \"lib.typ\"\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        fixture.join("lib.typ"),
        ("#let diagram = [Source → GraphArch]").as_ref(),
    )
    .await?;
    publish(
        packages.path(),
        "#import \"@preview/fletcher:0.6.0\": diagram\n#diagram",
    )
    .await
}

#[tokio::test]
#[ignore = "requires the pinned local Typst packages"]
async fn installed_fletcher_publishes_html_and_pdf_from_restored_graph()
-> Result<()> {
    let packages = std::env::var_os("GRAPHARCH_TYPST_PACKAGES")
        .context("GRAPHARCH_TYPST_PACKAGES is required")?;
    publish(Path::new(&packages), REAL_DIAGRAM).await
}

async fn publish(packages: &Path, code: &str) -> Result<()> {
    let source = tempfile::tempdir()?;
    let root = async_fs_io::canonicalize(source.path()).await?;
    let project = "urn:specification:project";
    let route = "diagrams/out/diagram.svg";
    let asset = identity("local-image-asset", &[project, route]);
    let definitions = source.path().join("project.ttl");
    let authored = include_str!("../../examples/specification/project.ttl")
        .replace(
            "A publication is a view",
            "![Source flows into GraphArch](diagrams/out/diagram.svg)\n\nA \
             publication is a view",
        );
    async_fs_io::write_bytes(&definitions, (format!(r#"{authored}
ex:project ga:collector ex:fletcher .
ex:fletcher a ga:CollectorUse; ga:collectorType ga:FletcherFileCollector; ga:source "diagram.typ"; ga:destination "{route}" .
ex:scope ga:include {asset} .
ex:intro-body ga:asset {asset}; ga:reference ex:fletcher-reference .
ex:fletcher-reference a ga:ExternalReference; dct:identifier "{route}"; ga:url "{asset_url}"; ga:asset {asset} .
"#, asset_url = asset.as_str())).as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("diagram.typ"),
        (code).as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new(project, "urn:fletcher:definitions", definitions)?
        .collect(&writer)
        .await?;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project).await?,
    );
    let bindings =
        diagram_bindings::bindings(&view, project, &root, &root).await?;
    assert_eq!(bindings[route], asset);
    configured::collect(
        &root,
        &dataset,
        &writer,
        project,
        1,
        &Default::default(),
    )
    .await?;
    async_fs_io::remove_dir_all(source.path()).await?;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_collected_for(project).await?,
    );
    let diagram = identity("fletcher-source", &[
        project,
        "urn:specification:fletcher",
        "diagram.typ",
    ]);
    assert_eq!(view.text(&diagram, "body").await?, code);
    FletcherDocumentor::new(&dataset, project)
        .with_packages(packages)
        .document(&writer)
        .await?;
    let revision = Assembler::new(dataset.clone()).assemble(project).await?;
    let plan = TargetPlanner::new(dataset.clone(), revision)
        .resolve(
            project,
            &NamedNode::new("urn:specification:target")?,
            &writer,
        )
        .await?;
    drop(writer);
    worker.await??;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    dataset.export(archive.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(published) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plan, output.path())
        .await?
    else {
        panic!("publication required");
    };
    let html =
        tokio::fs::read_to_string(published.directory.join("index.html"))
            .await?;
    assert!(
        html.contains("alt=\"Source flows into GraphArch\""),
        "{html}"
    );
    assert!(
        tokio::fs::read_to_string(published.typst_source())
            .await?
            .contains("#image(")
    );
    assert!(
        tokio::fs::read(published.pdf().context("published PDF edition")?)
            .await?
            .starts_with(b"%PDF-")
    );
    Ok(())
}
