//! Bind every collected website page and asset to the target: one placement
//! and component per page, in path order with repository licences last as
//! appendices, and each page's topics included in the target scope.
use {
    super::page_room::PageRoom,
    anyhow::{Result, ensure},
    grapharch_collectors_markdown::GeneratedMarkdownFiles,
    grapharch_core::{
        LICENCE_ROLE,
        dataset::{Dataset, identity},
        documentor::Documentor,
        namespace::term,
        site_issue::{IssueRecorder, SiteIssue},
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentors_diagram::MermaidDocumentor,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

/// Write every generated page of the website and bind all its pages.
pub(crate) async fn bind(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    target: &str,
) -> Result<()> {
    document(dataset, writer, project, target).await?;
    place(dataset, writer, project, target).await
}

/// Write every generated page of the website.
pub(crate) async fn document(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    target: &str,
) -> Result<()> {
    grapharch_collectors_markdown::adr::collect(dataset, writer, project)
        .await?;
    // A profile that omits Code keeps the repository facts for Repository,
    // but no Code pages are written from them.
    let (omitted, _) = grapharch_core::chapter::OmittedChapters::of_target(
        &RevisionView::new(
            dataset.clone(),
            dataset.snapshot_collected_for(project).await?,
        ),
        &NamedNode::new(target)?,
    )
    .await?;
    if omitted.shows(&grapharch_core::chapter::ChapterIri::code()) {
        grapharch_documentors_pages::code::document(
            dataset,
            writer,
            &GeneratedMarkdownFiles,
            &NamedNode::new(project)?,
        )
        .await?;
    }
    grapharch_documentors_inventory::publication_inventory::document(
        dataset,
        project,
        writer,
        &GeneratedMarkdownFiles,
    )
    .await?;
    MermaidDocumentor::new(
        dataset.clone(),
        dataset.snapshot_collected_for(project).await?,
        project,
    )?
    .document(writer)
    .await?;
    // Data elements have pages whether or not the website shows use cases.
    grapharch_documentors_use_cases::pages::document(
        dataset,
        writer,
        &GeneratedMarkdownFiles,
        project,
        omitted.shows(&grapharch_core::chapter::ChapterIri::use_cases()),
    )
    .await?;
    // Schema pages exist before Datasets links a schema file's home.
    grapharch_documentors_pages::schemas::document(
        dataset,
        writer,
        &GeneratedMarkdownFiles,
        project,
    )
    .await?;
    grapharch_documentors_pages::datasets::document(
        dataset,
        writer,
        &GeneratedMarkdownFiles,
        project,
    )
    .await?;
    grapharch_documentors_pages::file_homes::FileHomes::verify(
        &RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project).await?,
        ),
    )
    .await?;
    grapharch_documentors_pages::specs::document(
        dataset,
        writer,
        &GeneratedMarkdownFiles,
        project,
    )
    .await?;
    grapharch_documentors_pages::chapters::document(
        dataset,
        writer,
        &GeneratedMarkdownFiles,
        project,
    )
    .await?;
    super::navigation::bind(dataset, writer, project).await
}

/// Bind every page of the website, all of which are written, to `target`.
pub(crate) async fn place(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    target: &str,
) -> Result<()> {
    place_within(PageRoom::new(), dataset, writer, project, target).await
}

/// Bind the pages there is room for, and report the others.
async fn place_within(
    mut room: PageRoom,
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    target: &str,
) -> Result<()> {
    let snapshot = dataset.snapshot_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    let target = NamedNode::new(target)?;
    ensure!(
        view.renderer(&target).await?.as_str() == "website",
        "build-site requires a website target"
    );
    let scope = view.node(&target, "scope").await?;
    let profile = view.node(&target, "profile").await?;
    let chapter = match view.optional(&target, "pdfChapterPath").await? {
        Some(Term::Literal(path)) => {
            let path = path.value().to_owned();
            let directory = path
                .strip_suffix("/index.md")
                .filter(|directory| !directory.is_empty())
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "pdfChapterPath must name a directory index.md"
                    )
                })?
                .to_owned();
            Some((path, format!("{directory}/")))
        },
        Some(_) => {
            anyhow::bail!("pdfChapterPath must be a source path literal")
        },
        None => None,
    };
    let path_order = chapter.as_ref().map_or_else(
        || "?path".to_owned(),
        |(path, directory)| {
            format!(
                "IF(?path = {}, {}, ?path)",
                Literal::new_simple_literal(path),
                Literal::new_simple_literal(directory),
            )
        },
    );
    let pattern = view.pattern(
        &format!("?fragment a ?kind ; {} ?path", term("sourcePath")),
        0,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?fragment ?path ?generated ?sectioned ?licence \
             WHERE {{ VALUES ?kind {{ {} {} {} }} {pattern} OPTIONAL {{ \
             {generated} BIND(true AS ?generated) }} OPTIONAL {{ {sectioned} \
             BIND(true AS ?sectioned) }} OPTIONAL {{ {licence} BIND(true AS \
             ?licence) }} }} ORDER BY (BOUND(?licence)) ({path_order}) ?path",
            term("Page"),
            term("TextAsset"),
            term("BinaryAsset"),
            generated = view.pattern(
                &format!("?fragment {} ?section", term("section")),
                1
            ),
            sectioned = view.pattern(
                &format!("?fragment {} ?section", term("chapter")),
                2
            ),
            licence = view.pattern(
                &format!(
                    "?fragment a {}, {}",
                    term("Page"),
                    term("RepositoryLicense")
                ),
                3
            )
        ))
        .await?;
    let owner = identity("website-bindings", &[project, target.as_str()]);
    let mut stream = writer
        .begin(
            project,
            owner.as_str(),
            target.as_str(),
            &format!("website-bindings-v5:{snapshot}"),
        )
        .await?;
    let mut chapter_placement = None;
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
        let Term::Literal(path) = &row["path"] else {
            anyhow::bail!("website source path must be a literal")
        };
        let Some(order) =
            room.admit(path.value(), row.get("generated").is_none())
        else {
            continue;
        };
        // A page no documentor placed in a section, other than a section
        // landing page, is documentation.
        if row.get("generated").is_none() &&
            row.get("sectioned").is_none() &&
            view.has_type(fragment, "Page").await?
        {
            stream
                .write(Quad::new(
                    fragment.clone(),
                    term("chapter"),
                    grapharch_core::chapter::ChapterIri::documentation()
                        .as_named_node()
                        .clone(),
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        let component = identity("website-component", &[
            target.as_str(),
            fragment.as_str(),
        ]);
        let placement = identity("website-placement", &[
            target.as_str(),
            fragment.as_str(),
        ]);
        let title =
            grapharch_render_engine::page_title(&view, fragment).await?;
        let bindings: [(NamedNode, NamedNode, oxrdf::Term); 6] = [
            (
                profile.clone(),
                term("placement"),
                placement.clone().into(),
            ),
            (
                placement.clone(),
                NamedNode::new_unchecked(grapharch_core::namespace::RDF_TYPE),
                term("Placement").into(),
            ),
            (
                placement.clone(),
                term("component"),
                component.clone().into(),
            ),
            (
                placement.clone(),
                term("order"),
                Literal::from(order).into(),
            ),
            (
                component.clone(),
                NamedNode::new_unchecked(grapharch_core::namespace::RDF_TYPE),
                term("Component").into(),
            ),
            (
                component.clone(),
                NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
                Literal::new_simple_literal(title).into(),
            ),
        ];
        let licence = row.get("licence").is_some().then(|| {
            [
                ("sectionKind", "appendix"),
                ("sectionRole", LICENCE_ROLE),
                ("normativity", "informative"),
            ]
            .map(|(field, value)| {
                (
                    placement.clone(),
                    term(field),
                    Literal::new_simple_literal(value).into(),
                )
            })
        });
        for (subject, predicate, object) in
            bindings.into_iter().chain(licence.into_iter().flatten())
        {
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
            if let Some((index, directory)) = &chapter {
                let Term::Literal(path) = &row["path"] else {
                    anyhow::bail!("website source path must be a literal");
                };
                if path.value() == index {
                    ensure!(
                        chapter_placement.replace(placement.clone()).is_none(),
                        "ambiguous PDF chapter source path {index}"
                    );
                } else if path.value().starts_with(directory) &&
                    row.get("licence").is_none()
                {
                    let parent =
                        chapter_placement.as_ref().ok_or_else(|| {
                            anyhow::anyhow!(
                                "PDF chapter source path must identify a \
                                 collected page: {index}"
                            )
                        })?;
                    stream
                        .write(Quad::new(
                            placement.clone(),
                            term("parentPlacement"),
                            parent.clone(),
                            GraphName::DefaultGraph,
                        ))
                        .await?;
                }
            }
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
    ensure!(
        chapter.is_none() || chapter_placement.is_some(),
        "pdfChapterPath must identify a collected page"
    );
    stream.complete().await?;
    let issues: Vec<_> = room
        .issue()
        .into_iter()
        .map(|issue| (issue, target.clone()))
        .collect();
    SiteIssue::record(
        IssueRecorder::WebsitePages,
        &issues,
        dataset,
        writer,
        project,
    )
    .await
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        grapharch_collectors_markdown::MarkdownFile,
        grapharch_collectors_rdf::RdfFile,
        grapharch_core::Collector,
    };

    #[tokio::test]
    async fn website_targets_retain_independent_binding_contributions()
    -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path().to_owned();
        async_fs_io::write_bytes(
            root.join("index.md"),
            ("---\ntitle: Home\ngrapharch:\n  subject: \
              urn:website:home\n---\n# Home\nShared content.\n")
                .as_ref(),
        )
        .await?;
        let definitions = root.join("project.ttl");
        async_fs_io::write_bytes(
            &definitions, ("@prefix ga: <https://ekgf.org/ontology/grapharch#> . \
             <urn:project> a ga:Project ; ga:target <urn:one>, <urn:two> . \
             <urn:one> a ga:Target ; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer> ; ga:scope \
             <urn:scope:one> ; ga:profile <urn:profile:one> ; ga:destination \
             \"one\" . <urn:two> a ga:Target ; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer> ; \
             ga:scope <urn:scope:two> ; ga:profile <urn:profile:two> ; \
             ga:destination \"two\" . <urn:scope:one> a ga:Scope . \
             <urn:scope:two> a ga:Scope . <urn:profile:one> a ga:Profile . \
             <urn:profile:two> a ga:Profile .").as_ref())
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

    #[tokio::test]
    async fn pages_without_room_are_left_out_and_reported() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = async_fs_io::canonicalize(directory.path()).await?;
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let definitions = root.join("project.ttl");
        async_fs_io::write_bytes(
            &definitions,
            b"@prefix ga: <https://ekgf.org/ontology/grapharch#> . \
              <urn:project> a ga:Project ; ga:target <urn:site> . <urn:site> \
              a ga:Target ; ga:renderer ga:WebsiteRenderer ; ga:scope \
              <urn:scope> ; ga:profile <urn:profile> ; ga:destination \
              \"site\" . <urn:scope> a ga:Scope . <urn:profile> a \
              ga:Profile .",
        )
        .await?;
        RdfFile::new("urn:project", "urn:definitions", definitions)?
            .collect(&writer)
            .await?;
        for page in ["index", "quay-1", "quay-2", "quay-3"] {
            let path = root.join(format!("{page}.md"));
            async_fs_io::write_bytes(&path, b"---\ntitle: Page\n---\nText.\n")
                .await?;
            MarkdownFile::in_site(
                "urn:project",
                &format!("urn:page:{page}"),
                root.clone(),
                path,
            )?
            .collect(&writer)
            .await?;
        }
        place_within(
            PageRoom::of(2, 10, 0),
            &dataset,
            &writer,
            "urn:project",
            "urn:site",
        )
        .await?;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for("urn:project").await?,
        );
        let mut placements = view
            .objects(&NamedNode::new("urn:profile")?, "placement")
            .await?;
        let mut placed = 0;
        while placements.next().await?.is_some() {
            placed += 1;
        }
        assert_eq!(placed, 2);
        let mut rows = dataset
            .select(format!(
                "SELECT ?text WHERE {{ {} }}",
                view.pattern(
                    "?issue <http://www.w3.org/ns/shacl#resultMessage> ?text",
                    0
                )
            ))
            .await?;
        let Some(row) = rows.next().await? else {
            anyhow::bail!("the pages left out are not reported")
        };
        let text = row["text"].to_string();
        assert!(text.contains("quay-2.md"), "{text}");
        drop(writer);
        worker.await??;
        Ok(())
    }
}
