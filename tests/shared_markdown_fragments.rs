use {
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_collectors_markdown::MarkdownFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
};

const DEFINITIONS: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "Shared content"; ga:scope <urn:site-scope>; ga:target <urn:site>, <urn:pdf> .
<urn:site-scope> a ga:Scope .
<urn:site-profile> a ga:Profile; ga:theme ga:EkgfProjectTheme .
<urn:site> a ga:Target; dct:title "Shared website"; ga:scope <urn:site-scope>; ga:profile <urn:site-profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:pdf-scope> a ga:Scope; ga:include <urn:shared:page>; ga:traverse ga:topic; ga:maxDepth 1 .
<urn:pdf-profile> a ga:Profile; ga:theme ga:OverviewTheme; ga:placement <urn:pdf-placement> .
<urn:grapharch:example-authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en ; <https://ekgf.org/ontology/grapharch#slug> "example" . <urn:pdf> a ga:Target; dct:title "Shared overview"; ga:scope <urn:pdf-scope>; ga:profile <urn:pdf-profile>; ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "pdf" ; <https://ekgf.org/ontology/grapharch#publisher> <urn:grapharch:example-authority>; ga:destination "pdf" .
<urn:pdf-placement> a ga:Placement; ga:component <urn:shared:component>; ga:order 1 .
<urn:shared:component> a ga:Component; dct:title "Shared explanation"; ga:fragment <urn:shared:section> .
"#;

fn source(sentence: &str) -> String {
    format!(
        "---\ntitle: Shared explanation\npermalink: /\ngrapharch:\n  subject: \
         urn:shared:page\n  fragment: urn:shared:whole\n  fragments:\n    \
         shared-explanation: urn:shared:section\n---\n# Shared \
         explanation\n\n{sentence}\n\n## Website details\n\nAdditional \
         website-only detail.\n"
    )
}

#[tokio::test]
async fn one_canonical_edit_updates_html_and_pdf_from_shared_restored_fragments()
-> Result<()> {
    for sentence in [
        "The original canonical explanation.",
        "The revised canonical explanation.",
    ] {
        let input = tempfile::tempdir()?;
        let settings = input.path().join("project.ttl");
        async_fs_io::write_bytes(&settings, (DEFINITIONS).as_ref()).await?;
        async_fs_io::write_bytes(
            input.path().join("index.md"),
            (source(sentence).replace(
                sentence,
                &format!(
                    "{sentence}\n\n![Shared illustration](assets/model.svg)"
                ),
            ))
            .as_ref(),
        )
        .await?;
        async_fs_io::create_dir(input.path().join("assets")).await?;
        async_fs_io::write_bytes(input.path().join("assets/model.svg"), (r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60"><rect width="120" height="60" fill="#4949b5"/></svg>"##).as_ref()).await?;
        let collected = website::collect(
            input.path(),
            &settings,
            "urn:project",
            "urn:site",
            2,
        )
        .await?;
        let dataset = collected.dataset;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for("urn:project").await?,
        );
        let section = NamedNode::new("urn:shared:section")?;
        assert!(view.text(&section, "body").await?.contains(sentence));
        assert_eq!(
            view.node(&section, "derivedFrom").await?.as_str(),
            "urn:shared:whole"
        );
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
        let revision = Assembler::new(dataset.clone())
            .assemble("urn:project")
            .await?;
        let pdf = TargetPlanner::new(dataset.clone(), revision)
            .resolve(
                "urn:project",
                &NamedNode::new("urn:pdf")?,
                &writer,
            )
            .await?;
        drop(writer);
        worker.await??;
        let export = tempfile::tempdir()?;
        let archive = export.path().join("kg.nq");
        dataset.export(archive.clone()).await?;
        input.close()?;
        let restored = Dataset::memory()?;
        restored.import(archive).await?;
        let output = tempfile::tempdir()?;
        for (plan, file) in
            [(&collected.plan, "index.html"), (&pdf, "main.typ")]
        {
            let PublishOutcome::Published(publication) =
                Publisher::new(restored.clone())
                    .with_edition(grapharch_core::pdf_name::Edition::Default)
                    .render(plan, output.path())
                    .await?
            else {
                panic!("publication required")
            };
            let path = if file == "main.typ" {
                publication.typst_source()
            } else {
                publication.directory.join(file)
            };
            let body = tokio::fs::read_to_string(path).await?;
            assert!(
                body.contains(sentence),
                "{file} did not use the canonical fragment"
            );
            // A PDF-only target embeds its images in the PDF it owns.
            assert!(
                file == "main.typ" ||
                    publication.manifest.files.iter().any(|path| {
                        path.starts_with("assets/") && path.ends_with(".svg")
                    }),
                "{file} must retain its local image"
            );
            if file == "main.typ" {
                assert!(!body.contains("Additional website-only detail."));
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn invalid_fragment_selections_fail_explicitly() -> Result<()> {
    for (hints, message) in [
        (
            "    missing-heading: urn:shared:section",
            "missing Markdown section anchor",
        ),
        (
            "    shared-explanation: urn:shared:whole",
            "distinct from the whole fragment",
        ),
        (
            "    shared-explanation: urn:shared:section\n    website-details: \
             urn:shared:section",
            "duplicate Markdown fragment IRI",
        ),
    ] {
        let input = tempfile::tempdir()?;
        let path = input.path().join("source.md");
        let body = source("Canonical prose.").replace(
            "    shared-explanation: urn:shared:section",
            hints,
        );
        async_fs_io::write_bytes(&path, (body).as_ref()).await?;
        let dataset = Dataset::memory()?;
        let (writer, worker) = GraphWriter::spawn(dataset, 4, 1024 * 1024)?;
        let result = MarkdownFile::new("urn:project", "urn:collector", path)?
            .collect(&writer)
            .await;
        drop(writer);
        worker.await??;
        assert!(format!("{:#}", result.unwrap_err()).contains(message));
    }
    Ok(())
}

#[tokio::test]
async fn standalone_and_website_collectors_keep_the_same_fragment_identities()
-> Result<()> {
    let input = tempfile::tempdir()?;
    let path = input.path().join("index.md");
    async_fs_io::write_bytes(
        &path,
        (source("Canonical source text.")).as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
    MarkdownFile::new(
        "urn:standalone",
        "urn:standalone:collector",
        path.clone(),
    )?
    .collect(&writer)
    .await?;
    MarkdownFile::in_site(
        "urn:website",
        "urn:website:collector",
        input.path().to_path_buf(),
        path,
    )?
    .collect(&writer)
    .await?;
    for project in ["urn:standalone", "urn:website"] {
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project).await?,
        );
        let whole = NamedNode::new("urn:shared:whole")?;
        let section = NamedNode::new("urn:shared:section")?;
        assert!(
            view.text(&whole, "body")
                .await?
                .contains("Canonical source text.")
        );
        assert!(
            view.text(&section, "body")
                .await?
                .contains("Canonical source text.")
        );
        assert_eq!(view.node(&section, "derivedFrom").await?, whole);
    }
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn missing_and_escaping_local_markdown_images_are_quality_issues()
-> Result<()> {
    for destination in ["assets/missing.svg", "../outside.svg"] {
        let parent = tempfile::tempdir()?;
        let root = parent.path().join("site");
        async_fs_io::create_dir(&root).await?;
        async_fs_io::write_bytes(
            parent.path().join("outside.svg"),
            (r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#).as_ref(),
        )
        .await?;
        let settings = root.join("project.ttl");
        async_fs_io::write_bytes(&settings, (DEFINITIONS).as_ref()).await?;
        async_fs_io::write_bytes(
            root.join("index.md"),
            (source(&format!("![Invalid image]({destination})"))).as_ref(),
        )
        .await?;
        let built =
            website::collect(&root, &settings, "urn:project", "urn:site", 2)
                .await?;
        let mut issues = built
            .dataset
            .select(format!(
                "SELECT ?message WHERE {{ GRAPH ?g {{ ?issue \
                 <http://www.w3.org/ns/shacl#sourceConstraintComponent> \
                 <{}> ; <http://www.w3.org/ns/shacl#resultMessage> ?message \
                 }} }}",
                grapharch_core::issue_kind::IssueKind::for_code(
                    "image-unresolved"
                )
                .iri()
                .as_str()
            ))
            .await?;
        let row = issues.next().await?.expect("the refused image is an issue");
        let message = row["message"].to_string();
        assert!(
            message.contains(destination) &&
                message.contains(
                    if destination.starts_with("..") {
                        "inside the documentation root"
                    } else {
                        "does not exist"
                    }
                ),
            "{message}"
        );
        let mut assets = built
            .dataset
            .select(
                "SELECT ?asset WHERE { GRAPH ?g { ?asset a \
                 <https://ekgf.org/ontology/grapharch#BinaryAsset> } } LIMIT 1"
                    .to_owned(),
            )
            .await?;
        assert!(
            assets.next().await?.is_none(),
            "a refused image is never retained"
        );
    }
    Ok(())
}
