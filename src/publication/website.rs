//! Discover a Markdown documentation tree, collect independent files in
//! parallel, and assemble a website plan. Rendering only reads that pinned KG.
pub(crate) mod discovery;
pub(crate) mod exclusions;
mod native_models;
mod pages;
pub(crate) use pages::SitePages;
mod navigation;

use {
    super::{
        assembly::Assembler,
        collect::{Collector, RdfFile, collect_all},
        dataset::{Dataset, identity},
        document::{Documentor, MermaidDocumentor},
        plan::{ResolvedPlan, TargetPlanner},
        term,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, ensure},
    oxrdf::{GraphName, Literal, NamedNode, Quad},
    std::{path::Path, sync::Arc},
};

/// A complete collected dataset and immutable website plan.
pub struct CollectedWebsite {
    /// Sources, metadata, and planning contributions.
    pub dataset: Dataset,
    /// Renderer input that remains usable after dataset export/import.
    pub plan:    ResolvedPlan,
}

/// Build a website plan from a bounded documentation tree and RDF definitions.
/// Hidden and underscore-prefixed directories are excluded from discovery.
/// Supported sources are Markdown pages, SVG/PNG/JPEG images, and `.ttl`/`.txt`
/// downloads plus CNAME.
pub async fn collect(
    source: &Path,
    definitions: &Path,
    project: &str,
    target: &str,
    concurrency: usize,
) -> Result<CollectedWebsite> {
    collect_with_asset_factory(
        source,
        definitions,
        project,
        target,
        concurrency,
        &super::collect::default_http_image_factory,
    )
    .await
}

/// Build a site with an explicit factory for retained image sources. Source
/// requests are deduplicated across the complete Markdown batch before any
/// specialized image collector runs.
pub async fn collect_with_asset_factory(
    source: &Path,
    definitions: &Path,
    project: &str,
    target: &str,
    concurrency: usize,
    asset_factory: &super::collect::AssetCollectorFactory<'_>,
) -> Result<CollectedWebsite> {
    collect_with_configuration(
        source,
        definitions,
        project,
        target,
        concurrency,
        asset_factory,
        SourceConfiguration {
            collector:        Arc::new(RdfFile::new(
                project,
                "urn:grapharch:website-definitions",
                definitions.to_owned(),
            )?),
            mkdocs_metadata:  false,
            repository:       None,
            extra_collectors: Vec::new(),
        },
    )
    .await
}

pub(crate) struct SourceConfiguration {
    pub collector:        Arc<dyn Collector>,
    pub mkdocs_metadata:  bool,
    pub repository:       Option<Arc<super::collect::git::RepositoryScan>>,
    pub extra_collectors: Vec<Arc<dyn Collector>>,
}

pub(crate) async fn collect_with_configuration(
    source: &Path,
    definitions: &Path,
    project: &str,
    target: &str,
    concurrency: usize,
    asset_factory: &super::collect::AssetCollectorFactory<'_>,
    configuration: SourceConfiguration,
) -> Result<CollectedWebsite> {
    let source = tokio::fs::canonicalize(source).await?;
    let definitions = tokio::fs::canonicalize(definitions).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 16, 4 * 1024 * 1024)?;
    let result = async {
        configuration.collector.collect(&writer).await?;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_collected_for(project).await?,
        );
        let pages = pages::SitePages {
            source:          &source,
            repository:      configuration.repository.as_deref(),
            mkdocs_metadata: configuration.mkdocs_metadata,
            skip:            Some(&definitions),
        }
        .collectors(&view, project)
        .await?;
        let mut work: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: 256 discovered sources and two repository records.
        ensure!(
            configuration.extra_collectors.len() <= 64,
            "website exceeds 64 explicit auxiliary collectors"
        );
        work.extend(configuration.extra_collectors);
        if let Some(repository) = &configuration.repository {
            work.push(repository.provenance.clone());
        }
        let mut repositories = Vec::new(); // bounded: source tree and definitions can name at most two enclosing clones.
        for directory in [
            source.as_path(),
            definitions
                .parent()
                .expect("canonical definitions have a parent"),
        ] {
            if let Some(scan) =
                super::collect::git::enclosing_repository(directory, project)
                    .await? &&
                !repositories.contains(&scan.root)
            {
                repositories.push(scan.root);
                work.push(scan.provenance);
            }
        }
        work.extend(pages);
        collect_all(work, &writer, concurrency).await?;

        super::collect::configured::collect(
            &source,
            &dataset,
            &writer,
            project,
            concurrency,
        )
        .await?;

        super::document::plantuml::document(&dataset, project, &writer).await?;
        super::document::use_cases::authored::document(
            &dataset, project, &writer,
        )
        .await?;
        native_models::collect(
            &source,
            &dataset,
            &writer,
            project,
            concurrency,
        )
        .await?;
        let images = super::collect::http_image_collectors_with_factory(
            &dataset,
            project,
            asset_factory,
        )
        .await?;
        collect_all(images, &writer, concurrency).await?;
        let revisions =
            super::repository::page_revisions::collectors(&dataset, project)
                .await?;
        collect_all(revisions, &writer, concurrency).await?;

        super::collect::people::collect(
            &dataset,
            &writer,
            project,
            concurrency,
        )
        .await?;
        super::ontology_specification::collect(
            &source, &dataset, &writer, project,
        )
        .await?;
        let source_view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project).await?,
        );
        if let Some(value) = source_view
            .optional(&NamedNode::new(project)?, "showcasesSource")
            .await?
        {
            let oxrdf::Term::Literal(path) = value else {
                anyhow::bail!(
                    "showcasesSource must be a directory path literal"
                )
            };
            let root =
                tokio::fs::canonicalize(source.join(path.value())).await?;
            super::gallery::collect(&root, &dataset, &writer, project).await?;
        }
        bind(&dataset, &writer, project, target).await?;
        let revision =
            Assembler::new(dataset.clone()).assemble(project).await?;
        TargetPlanner::new(dataset.clone(), revision)
            .resolve(project, &NamedNode::new(target)?, &writer)
            .await
    }
    .await;
    drop(writer);
    worker.await??;
    Ok(CollectedWebsite { dataset, plan: result? })
}

pub(crate) async fn bind(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    target: &str,
) -> Result<()> {
    super::document::code::document(dataset, writer, &NamedNode::new(project)?)
        .await?;
    super::document::publication_inventory::document(dataset, project, writer)
        .await?;
    MermaidDocumentor::new(
        dataset.clone(),
        dataset.snapshot_collected_for(project).await?,
        project,
    )?
    .document(writer)
    .await?;
    super::document::data_elements::document(dataset, writer, project).await?;
    super::document::datasets::document(dataset, writer, project).await?;
    super::document::schemas::document(dataset, writer, project).await?;
    super::document::site_sections::document(dataset, writer, project).await?;
    navigation::bind(dataset, writer, project).await?;
    let snapshot = dataset.snapshot_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    let target = NamedNode::new(target)?;
    ensure!(
        view.renderer(&target).await?.as_str() == "website",
        "build-site requires a website target"
    );
    let scope = view.node(&target, "scope").await?;
    let profile = view.node(&target, "profile").await?;
    let pattern = view.pattern(
        &format!("?fragment a ?kind ; {} ?path", term("sourcePath")),
        0,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?fragment ?path ?generated ?sectioned WHERE {{ \
             VALUES ?kind {{ {} {} {} }} {pattern} OPTIONAL {{ {generated} \
             BIND(true AS ?generated) }} OPTIONAL {{ {sectioned} BIND(true AS \
             ?sectioned) }} }} ORDER BY ?path",
            term("Page"),
            term("TextAsset"),
            term("BinaryAsset"),
            generated = view.pattern(
                &format!("?fragment {} ?subsection", term("siteSubsection")),
                1
            ),
            sectioned = view.pattern(
                &format!("?fragment a {}", term("SectionLandingPage")),
                2
            )
        ))
        .await?;
    let owner = identity("website-bindings", &[project, target.as_str()]);
    let mut stream = writer
        .begin(
            project,
            owner.as_str(),
            target.as_str(),
            &format!("website-bindings-v4:{snapshot}"),
        )
        .await?;
    let mut order = 0u32;
    let mut authored = 0u32;
    while let Some(row) = rows.next().await? {
        let oxrdf::Term::NamedNode(fragment) = &row["fragment"] else {
            anyhow::bail!("website fragment must be an IRI")
        };
        if view.has_type(fragment, "BinaryAsset").await? {
            stream
                .write(Quad::new(
                    scope.clone(),
                    term("include"),
                    fragment.clone(),
                    GraphName::DefaultGraph,
                ))
                .await?;
            continue;
        }
        order += 1;
        if row.get("generated").is_none() {
            authored += 1;
        }
        // A page no documentor placed in a subsection, other than a section
        // landing page, is documentation.
        if row.get("generated").is_none() &&
            row.get("sectioned").is_none() &&
            view.has_type(fragment, "Page").await?
        {
            stream
                .write(Quad::new(
                    fragment.clone(),
                    term("siteSection"),
                    crate::publication::site_section::SectionIri::documentation()
                        .as_named_node()
                        .clone(),
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        ensure!(
            authored <= 256 &&
                order <= 256 + super::document::code::MAX_PAGES as u32,
            "website exceeds authored or generated section page budget"
        );
        let component = identity("website-component", &[
            target.as_str(),
            fragment.as_str(),
        ]);
        let placement = identity("website-placement", &[
            target.as_str(),
            fragment.as_str(),
        ]);
        let title = super::render::page_title(&view, fragment).await?;
        let bindings: [(NamedNode, NamedNode, oxrdf::Term); 6] = [
            (
                profile.clone(),
                term("placement"),
                placement.clone().into(),
            ),
            (
                placement.clone(),
                NamedNode::new_unchecked(super::RDF_TYPE),
                term("Placement").into(),
            ),
            (
                placement.clone(),
                term("component"),
                component.clone().into(),
            ),
            (
                placement,
                term("order"),
                Literal::from(order).into(),
            ),
            (
                component.clone(),
                NamedNode::new_unchecked(super::RDF_TYPE),
                term("Component").into(),
            ),
            (
                component.clone(),
                NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
                Literal::new_simple_literal(title).into(),
            ),
        ];
        for (subject, predicate, object) in bindings {
            stream
                .write(Quad::new(
                    subject,
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        if view.has_type(fragment, "Page").await? {
            let mut topics = view.objects(fragment, "topic").await?;
            while let Some(row) = topics.next().await? {
                let oxrdf::Term::NamedNode(topic) = &row["value"] else {
                    anyhow::bail!("topic must be an IRI")
                };
                let part = view.node(topic, "fragment").await?;
                let mut subjects = view.objects(&part, "subject").await?;
                while let Some(row) = subjects.next().await? {
                    let oxrdf::Term::NamedNode(subject) = &row["value"] else {
                        anyhow::bail!("fragment subject must be an IRI")
                    };
                    stream
                        .write(Quad::new(
                            scope.clone(),
                            term("include"),
                            subject.clone(),
                            GraphName::DefaultGraph,
                        ))
                        .await?;
                }
                stream
                    .write(Quad::new(
                        scope.clone(),
                        term("include"),
                        topic.clone(),
                        GraphName::DefaultGraph,
                    ))
                    .await?;
                stream
                    .write(Quad::new(
                        component.clone(),
                        term("fragment"),
                        part,
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
        } else {
            stream
                .write(Quad::new(
                    scope.clone(),
                    term("include"),
                    fragment.clone(),
                    GraphName::DefaultGraph,
                ))
                .await?;
            stream
                .write(Quad::new(
                    component,
                    term("fragment"),
                    fragment.clone(),
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
    }
    stream.complete().await
}

#[cfg(test)]
mod tests {
    use {super::*, crate::publication::collect::MarkdownFile};

    #[tokio::test]
    async fn website_targets_retain_independent_binding_contributions()
    -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path().to_owned();
        tokio::fs::write(
            root.join("index.md"),
            "---\ntitle: Home\ngrapharch:\n  subject: \
             urn:website:home\n---\n# Home\nShared content.\n",
        )
        .await?;
        let definitions = root.join("project.ttl");
        tokio::fs::write(
            &definitions,
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> . \
             <urn:project> a ga:Project ; ga:target <urn:one>, <urn:two> . \
             <urn:one> a ga:Target ; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer> ; ga:scope \
             <urn:scope:one> ; ga:profile <urn:profile:one> ; ga:destination \
             \"one\" . <urn:two> a ga:Target ; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer> ; \
             ga:scope <urn:scope:two> ; ga:profile <urn:profile:two> ; \
             ga:destination \"two\" . <urn:scope:one> a ga:Scope . \
             <urn:scope:two> a ga:Scope . <urn:profile:one> a ga:Profile . \
             <urn:profile:two> a ga:Profile .",
        )
        .await?;
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        RdfFile::new("urn:project", "urn:definitions", definitions)?
            .collect(&writer)
            .await?;
        MarkdownFile::in_site(
            "urn:project",
            "urn:page",
            root.clone(),
            root.join("index.md"),
        )?
        .collect(&writer)
        .await?;
        bind(&dataset, &writer, "urn:project", "urn:one").await?;
        bind(&dataset, &writer, "urn:project", "urn:two").await?;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for("urn:project").await?,
        );
        for profile in ["urn:profile:one", "urn:profile:two"] {
            let mut placements =
                view.objects(&NamedNode::new(profile)?, "placement").await?;
            assert!(
                placements.next().await?.is_some(),
                "bindings for {profile} were replaced by another website \
                 target"
            );
        }
        drop(writer);
        worker.await??;
        Ok(())
    }
}
