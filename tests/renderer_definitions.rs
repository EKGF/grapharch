#[allow(dead_code)]
#[path = "support/turtle.rs"]
mod turtle;

use {
    anyhow::Result,
    grapharch_core::definitions::{Renderer, Target},
    oxigraph::store::Store,
    oxrdf::NamedNode,
};

async fn target(renderer: &str) -> Result<Target> {
    let store = Store::new()?;
    turtle::load(
        &store,
        format!(
            "@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:t> \
             ga:scope <urn:s>; ga:profile <urn:p>; ga:destination \"site\"; \
             ga:renderer {renderer}. <urn:custom:WebsiteRenderer> a \
             ga:Renderer."
        ),
    )
    .await?;
    Target::read(&store, NamedNode::new("urn:t")?)
}

#[tokio::test]
async fn renderer_definitions_have_exact_shared_iri_identities() -> Result<()> {
    for (name, expected) in [
        ("HtmlRenderer", Renderer::Html),
        ("WebsiteRenderer", Renderer::Website),
        ("SpecificationRenderer", Renderer::Specification),
        (
            "SpecificationPagesRenderer",
            Renderer::SpecificationPages,
        ),
        ("BookshelfRenderer", Renderer::Bookshelf),
        ("TypstRenderer", Renderer::Typst),
    ] {
        assert_eq!(
            target(&format!("ga:{name}")).await?.renderer,
            expected
        );
    }
    Ok(())
}

#[tokio::test]
async fn rdf_renderer_targets_name_sources_instead_of_a_scope() -> Result<()> {
    let store = Store::new()?;
    turtle::load(
        &store,
        "@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:rdf> \
         ga:destination \"rdf\"; ga:renderer ga:RdfRenderer.",
    )
    .await?;
    let target = Target::read(&store, NamedNode::new("urn:rdf")?)?;
    assert_eq!(target.renderer, Renderer::Rdf);
    assert_eq!((target.scope, target.profile), (None, None));
    let error = target_rdf_with_scope().await.unwrap_err().to_string();
    assert!(error.contains("declares no ga:scope"), "{error}");
    Ok(())
}

async fn target_rdf_with_scope() -> Result<Target> {
    target("ga:RdfRenderer").await
}

#[tokio::test]
async fn literals_and_unknown_renderer_iris_are_rejected() {
    for renderer in [
        "\"website\"",
        "<urn:custom:WebsiteRenderer>",
        "ga:UnknownRenderer",
        "[]",
    ] {
        assert!(
            target(renderer).await.is_err(),
            "accepted {renderer}"
        );
    }
}

#[tokio::test]
async fn fragment_renderer_cannot_be_a_publication_target() {
    let error = target("ga:OwlClassDiagramRenderer")
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("fragment renderer"), "{error}");
    assert!(error.contains("publication target"), "{error}");
}

#[tokio::test]
async fn shared_definition_and_distinct_target_settings_survive_source_removal()
-> Result<()> {
    use {
        grapharch::registry::renderers::{PublishOutcome, Publisher},
        grapharch_collectors_rdf::RdfFile,
        grapharch_core::{
            Collector,
            dataset::Dataset,
            file_identity::testing::graph_writer,
            namespace::term,
            view::RevisionView,
        },
        grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    };
    let source = tempfile::tempdir()?;
    let file = source.path().join("project.ttl");
    let fixture = include_str!("fixtures/publication/projects.ttl")
        .replace("#SpecificationRenderer>", "#HtmlRenderer>")
        .replace("#TypstRenderer>", "#HtmlRenderer>");
    async_fs_io::write_bytes(&file, (fixture).as_ref()).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new(
        "urn:example:ontology-project",
        "urn:definitions",
        file,
    )?
    .collect(&writer)
    .await?;
    let assembler = Assembler::new(dataset.clone());
    let revision = assembler.assemble("urn:example:ontology-project").await?;
    assert_eq!(
        revision,
        assembler.assemble("urn:example:ontology-project").await?,
        "catalogue retention must be idempotent"
    );
    let planner = TargetPlanner::new(dataset.clone(), revision.clone());
    let mut plans = Vec::new(); // bounded: two configured target uses of one definition.
    for name in ["spec", "pdf"] {
        plans.push(
            planner
                .resolve(
                    "urn:example:ontology-project",
                    &NamedNode::new(format!("urn:example:{name}"))?,
                    &writer,
                )
                .await?,
        );
    }
    drop(writer);
    worker.await??;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("graph.nq");
    dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(source.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let view = RevisionView::new(restored.clone(), revision);
    assert!(view.has_type(&Renderer::Html.iri(), "Renderer").await?);
    assert!(
        view.has_type(&Renderer::Html.iri(), "PublicationRenderer")
            .await?
    );
    assert!(
        view.has_type(
            &term("OwlClassDiagramRenderer"),
            "FragmentRenderer"
        )
        .await?
    );
    assert!(
        target("ga:OwlClassDiagramRenderer").await.is_err(),
        "fragment renderers cannot be publication targets"
    );
    let mut labels = view
        .objects_by(
            &Renderer::Html.iri(),
            &NamedNode::new("http://www.w3.org/2000/01/rdf-schema#label")?,
        )
        .await?;
    assert!(labels.next().await?.is_some());
    for plan in &plans {
        let pinned = RevisionView::new(restored.clone(), plan.snapshot.clone());
        assert_eq!(
            pinned.node(&plan.id, "renderer").await?,
            term("HtmlRenderer")
        );
    }
    let publisher = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default);
    let mut destinations = Vec::new(); // bounded: two fixture publications.
    for plan in plans {
        let PublishOutcome::Published(artifact) =
            publisher.render(&plan, output.path()).await?
        else {
            panic!("publication required")
        };
        assert!(
            async_fs_io::try_exists(artifact.directory.join("index.html"))
                .await?
        );
        destinations.push(artifact.directory);
    }
    assert_ne!(destinations[0], destinations[1]);
    Ok(())
}
