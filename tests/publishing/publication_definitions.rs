//! What the resources of a project's configuration need, and what a message
//! about a mistake says.
use {
    crate::turtle,
    anyhow::{Result, ensure},
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        file_identity::testing::graph_writer,
        source_file::SourceRoot,
        view::RevisionView,
    },
    oxigraph::store::Store,
};

const PROJECTS: &str = include_str!("../fixtures/publication/projects.ttl");
const HARBOUR: &str = r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <urn:harbour:> .
ex:quay a ga:Placement ;
  dct:title "Quay" ;
  ga:component ex:intro ;
  ga:order 1 .
ex:intro a ga:Component .
ex:site a ga:Target ;
  ga:renderer ga:WebsiteRenderer ;
  ga:destination "site" ;
  ga:scope ex:all ;
  ga:profile ex:order .
ex:all a ga:Scope .
ex:order a ga:Profile ;
  ga:placement ex:quay .
ex:guide a ga:CollectorUse ;
  ga:collectorType ga:RdfFileCollector ;
  ga:source "ships.ttl" .
"#;

async fn fixture() -> Result<Store> {
    let store = Store::new()?;
    turtle::load(&store, PROJECTS.as_bytes()).await?;
    Ok(store)
}

/// Check the definitions in `files`, each a name and a text.
async fn validate(files: &[(&str, &str)]) -> Result<()> {
    let directory = tempfile::tempdir()?;
    let root = SourceRoot::enclosing(directory.path()).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    for (name, text) in files {
        let path = root.directory().join(name);
        async_fs_io::write_bytes(&path, text.as_bytes()).await?;
        RdfFile::new("urn:harbour", "urn:definitions", root.file(path))?
            .collect(&writer)
            .await?;
    }
    drop(writer);
    worker.await??;
    let snapshot = dataset.snapshot().await?;
    RevisionView::new(dataset, snapshot).validate().await
}

/// The message about the projects in which `from` is replaced by `to`.
async fn refused(from: &str, to: &str) -> Result<String> {
    ensure!(PROJECTS.contains(from), "no {from}");
    match validate(&[("projects.ttl", &PROJECTS.replacen(from, to, 1))]).await {
        Ok(()) => anyhow::bail!("accepted {to}"),
        Err(error) => Ok(format!("{error:#}")),
    }
}

#[tokio::test]
async fn a_mistake_names_the_file_the_line_and_what_to_write() -> Result<()> {
    for (from, to, message) in [
        (
            "ga:order 1 ",
            "dct:source ex:map ",
            "harbour.ttl:4: the ga:Placement \"Quay\" (<urn:harbour:quay>) \
             has no ga:order, which says where it comes among the others. Add \
             it, for example `ga:order 10`",
        ),
        (
            "ga:order 1 ",
            "ga:order 1 ;\n  ga:order 2 ",
            "harbour.ttl:8: the ga:Placement \"Quay\" (<urn:harbour:quay>) \
             has more than one ga:order: 1 in harbour.ttl:7, 2 in \
             harbour.ttl:8. Keep one of them",
        ),
        (
            "ga:order 1 ",
            "ga:order \"first\" ",
            "harbour.ttl:7: the ga:Placement \"Quay\" (<urn:harbour:quay>) \
             has the ga:order \"first\", which is not a whole number. Write a \
             whole number, for example `ga:order 10`",
        ),
        (
            "ga:component ex:intro ;\n",
            "\n",
            "harbour.ttl:4: the ga:Placement \"Quay\" (<urn:harbour:quay>) \
             has no ga:component, which names what is placed. Add it, for \
             example `ga:component ex:introduction`",
        ),
        (
            "ga:component ex:intro ;",
            "ga:component ex:outro ;",
            "harbour.ttl:6: the ga:Placement \"Quay\" (<urn:harbour:quay>) \
             has the ga:component <urn:harbour:outro>, which no file \
             describes as a ga:Component. Correct the identifier, or describe \
             it with `<urn:harbour:outro> a ga:Component`",
        ),
        (
            "  ga:profile ex:order .",
            "  dct:source ex:map .",
            "harbour.ttl:9: the ga:Target <urn:harbour:site> has no \
             ga:profile, which says which parts are published, and in which \
             order. Add it, for example `ga:profile ex:profile`",
        ),
        (
            "ga:WebsiteRenderer",
            "ga:WebRenderer",
            "harbour.ttl:10: the ga:Target <urn:harbour:site> has the \
             ga:renderer ga:WebRenderer, which GraphArch cannot use here. \
             Write one of ga:WebsiteRenderer, ga:SpecificationRenderer, \
             ga:SpecificationPagesRenderer, ga:BookshelfRenderer, \
             ga:HtmlRenderer, ga:TypstRenderer and ga:RdfRenderer",
        ),
        (
            "ga:destination \"site\"",
            "ga:destination ex:folder",
            "harbour.ttl:11: the ga:Target <urn:harbour:site> has the \
             ga:destination <urn:harbour:folder>, which is an identifier and \
             not text. Write text, for example `ga:destination \
             \"specification\"`",
        ),
        (
            "ga:RdfFileCollector",
            "\"rdf\"",
            "harbour.ttl:18: the ga:CollectorUse <urn:harbour:guide> has the \
             ga:collectorType \"rdf\", which is not an identifier. Write an \
             identifier without quotes, for example `ga:collectorType \
             ga:RdfFileCollector`",
        ),
        (
            "  ga:source \"ships.ttl\"",
            "  dct:source ex:map",
            "harbour.ttl:17: the ga:CollectorUse <urn:harbour:guide> has no \
             ga:source, which is the file or address to read. Add it, for \
             example `ga:source \"ontology.ttl\"`",
        ),
    ] {
        ensure!(HARBOUR.contains(from), "no {from}");
        let text = HARBOUR.replacen(from, to, 1);
        let Err(error) = validate(&[("harbour.ttl", &text)]).await else {
            anyhow::bail!("accepted {to}")
        };
        assert_eq!(format!("{error:#}"), message, "{to}");
    }
    validate(&[("harbour.ttl", HARBOUR)]).await
}

#[tokio::test]
async fn values_that_differ_are_named_with_their_files() -> Result<()> {
    let other = "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                 .\n<urn:harbour:quay> ga:order 3 .\n";
    let files = [("harbour.ttl", HARBOUR), ("other.ttl", other)];
    let error = validate(&files).await.unwrap_err().to_string();
    assert!(
        error.contains("1 in harbour.ttl:7, 3 in other.ttl:2"),
        "{error}"
    );
    Ok(())
}

#[tokio::test]
async fn three_generic_projects_and_multiple_targets_validate() -> Result<()> {
    validate(&[("projects.ttl", PROJECTS)]).await
}

#[tokio::test]
async fn an_unusable_value_is_refused() -> Result<()> {
    let spec = "ex:spec a ga:Target ; ga:scope ex:family ;";
    let depth = "ga:traverse ex:defines ; ga:maxDepth 2 .";
    let profile = "ga:placement ex:spec-intro .";
    for (from, to, named) in [
        (spec, "ex:spec a ga:Target ;", "no ga:scope"),
        (
            spec,
            "ex:spec a ga:Target ; ga:profile ex:reader-profile ; ga:scope \
             ex:family ;",
            "more than one ga:profile",
        ),
        (
            "ga:fragment ex:intro-fragment",
            "ga:fragment ex:intro-fragment, ex:absent",
            "ga:Fragment",
        ),
        (depth, "ga:maxDepth \"2\" .", "not a whole number"),
        (
            depth,
            "ga:traverse ex:defines .",
            "no ga:maxDepth",
        ),
        ("ga:subject ex:ontology-a ;", "", "no ga:subject"),
        (
            profile,
            "ga:placement ex:spec-intro ; ga:pdfStandard ga:PdfUa2 .",
            "Write ga:PdfUa1",
        ),
        (
            profile,
            "ga:placement ex:spec-intro ; ga:pdfStandard \"ua-1\" .",
            "`ga:pdfStandard ga:PdfUa1`",
        ),
    ] {
        let message = refused(from, to).await?;
        assert!(message.contains(named), "{to}: {message}");
    }
    Ok(())
}

#[tokio::test]
async fn other_usable_values_are_accepted() -> Result<()> {
    let standard = PROJECTS.replacen(
        "ga:placement ex:spec-intro .",
        "ga:placement ex:spec-intro ; ga:pdfStandard ga:PdfUa1 .",
        1,
    );
    let documentor = PROJECTS.replacen(
        "ga:processor ex:markdown ;",
        "ga:processor ex:documentor .\nex:documentor a ga:DocumentorUse \
         .\nex:authored",
        1,
    );
    for text in [standard, documentor] {
        validate(&[("projects.ttl", &text)]).await?;
    }
    // The same statement in two files does not compete with itself.
    let same =
        "<urn:example:spec> <https://ekgf.org/ontology/grapharch#profile> \
         <urn:example:spec-profile> .\n";
    validate(&[("projects.ttl", PROJECTS), ("same.ttl", same)]).await
}

#[tokio::test]
async fn target_domain_interface_preserves_independent_scope_and_profile()
-> anyhow::Result<()> {
    use {
        grapharch_core::definitions::{Renderer, Target},
        oxigraph::model::NamedNode,
    };
    let store = fixture().await?;
    let spec = Target::read(&store, NamedNode::new("urn:example:spec")?)?;
    let reader = Target::read(&store, NamedNode::new("urn:example:reader")?)?;
    assert_eq!(spec.renderer, Renderer::Html);
    assert_eq!(reader.renderer, Renderer::Html);
    assert_ne!(spec.scope, reader.scope);
    assert_ne!(spec.profile, reader.profile);
    Ok(())
}

#[tokio::test]
async fn vocabulary_and_shapes_are_valid_rdf() -> anyhow::Result<()> {
    for source in [
        include_str!("../../crates/grapharch-core/ontology/publication.ttl"),
        include_str!(
            "../../crates/grapharch-core/ontology/publication.shacl.ttl"
        ),
    ] {
        turtle::load(&Store::new()?, source).await?;
    }
    Ok(())
}
