//! Generate ontology reference publications and retain their artifacts in the
//! companion website KG. Sources are read only during collection/documentation.
use {
    super::{
        own_ontology::{OntologySource, OwnOntology},
        quick_build::CollectedData,
    },
    crate::registry::renderers::{PublishOutcome, Publisher},
    anyhow::{Context, Result, ensure},
    grapharch_class_diagram::ClassDiagrams,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::{Dataset, identity},
        documentor::Documentor,
        namespace::term,
        ontology::{self, DefinedTerms},
        pdf_name::Edition,
        reference::NamespaceTargets,
        source_file::{SourceFile, SourceRoot},
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentor_support::{
        prefix_limit::PrefixLimit,
        source_prefixes::SourcePrefixes,
    },
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    grapharch_known_vocabularies::Registry,
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    grapharch_preview::Pdfs,
    oxrdf::{Literal, NamedNode, Term},
    std::{
        collections::{BTreeMap, BTreeSet, HashSet},
        fmt,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

mod artifacts;
mod dependencies;
mod policy;
mod structure;
use structure::{placement, q};
pub(crate) use {
    artifacts::{PdfDestination, RenderedSpecification},
    policy::SourcePolicy,
};

/// Where the ontologies of the configured specifications come from.
pub(crate) struct SpecificationSources<'a> {
    /// The documentation root.
    pub(crate) root:     &'a Path,
    /// For an `ga:ontologySource` path, the other files whose terms belong
    /// to its ontology; the specification covers them too.
    // bounded: the discovered ontology files.
    pub(crate) members: BTreeMap<String, Vec<PathBuf>>,
    /// The GraphArch ontology, when the project publishes it.
    pub(crate) ontology: Option<&'a OwnOntology>,
}

/// Build every configured specification. `pdfs` says whether their PDF
/// editions are compiled now, and `edition` names them. Targets in `omitted`
/// are left out. A failure is a [`SpecificationFailure`] that names its target.
pub(crate) async fn collect(
    sources: SpecificationSources<'_>,
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    pdfs: Pdfs,
    edition: &Edition,
    omitted: &[NamedNode],
) -> Result<()> {
    let SpecificationSources { root, members, ontology } = sources;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project).await?,
    );
    let mut targets = view.objects(&NamedNode::new(project)?, "target").await?;
    let mut configured = Vec::new();
    while let Some(row) = targets.next().await? {
        let Term::NamedNode(target) = &row["value"] else {
            anyhow::bail!("publication target must be an IRI")
        };
        if let Some(source) = view.optional(target, "ontologySource").await? {
            let source = OntologySource::parse(&source)?;
            ensure!(
                configured.len() < 4,
                "website exceeds four ontology specification targets"
            );
            configured.push((target.clone(), source));
        }
    }
    if configured.is_empty() {
        return Ok(());
    }
    let term_targets = Registry::official_targets().await?;
    for (target, source) in configured {
        if omitted.contains(&target) {
            continue;
        }
        let others = members
            .get(&source.relative())
            .map(Vec::as_slice)
            .unwrap_or_default();
        build(
            root,
            dataset,
            writer,
            project,
            ConfiguredSource {
                target: &target,
                source: &source,
                members: others,
                ontology,
                term_targets: &term_targets,
            },
            pdfs,
            edition,
        )
        .await
        .with_context(|| SpecificationFailure(target.clone()))?;
    }
    Ok(())
}

/// The specification target that a website could not be built with, as the
/// context of the error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpecificationFailure(pub(crate) NamedNode);

impl fmt::Display for SpecificationFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "build the specification {}", self.0)
    }
}

/// One configured specification target and the files of its ontology.
struct ConfiguredSource<'a> {
    target:       &'a NamedNode,
    source:       &'a OntologySource,
    members:      &'a [PathBuf],
    ontology:     Option<&'a OwnOntology>,
    /// The official specifications of the known vocabularies.
    term_targets: &'a Arc<NamespaceTargets>,
}

async fn build(
    root: &Path,
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    source: ConfiguredSource<'_>,
    pdfs: Pdfs,
    edition: &Edition,
) -> Result<()> {
    let ConfiguredSource { target, source, members, ontology, term_targets } =
        source;
    let names = SourceRoot::enclosing(root).await?;
    let declaring = match source {
        OntologySource::File(path) => {
            let path = async_fs_io::canonicalize(root.join(path)).await?;
            ensure!(
                path.starts_with(root),
                "ontologySource escapes documentation root"
            );
            ensure!(
                !ontology::is_copy(&path).await?,
                "{} is a copy of GraphArch's own ontology, which is passed \
                 over; to publish that ontology, name it: ga:ontologySource \
                 \"{}\"^^xsd:anyURI",
                names.file(path).name(),
                ontology::IRI
            );
            names.file(path)
        },
        OntologySource::Own => {
            ontology
                .context("the project publishes the GraphArch ontology")?
                .declaring()?
        },
    };
    let collector = identity("ontology-source", &[project, target.as_str()]);
    let members = members.iter().map(|path| {
        ontology
            .and_then(|ontology| ontology.file(path))
            .unwrap_or_else(|| names.file(path))
    });
    // bounded: the discovered files of one ontology.
    let files: Vec<_> = std::iter::once(declaring).chain(members).collect();
    for file in &files {
        RdfFile::new(project, collector.as_str(), file.clone())?
            .as_content()
            .collect(writer)
            .await?;
    }
    let project_id = NamedNode::new(project)?;
    CollectedData::of(
        dataset,
        &project_id,
        BTreeSet::from([collector.clone()]),
        None,
    )
    .leave_out_unusable(writer)
    .await?;
    let rendered = SpecificationBuild {
        dataset,
        writer,
        project,
        target,
        collector: &collector,
        files: &files,
        policy: SourcePolicy::Configured,
        pdf_link: None,
        pdfs,
        edition,
        term_targets: Some(term_targets),
    }
    .render()
    .await?;
    let destination = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project).await?,
    )
    .text(target, "destination")
    .await?;
    rendered
        .retain(
            project,
            &destination,
            PdfDestination::Beside,
            writer,
        )
        .await
}

/// One ontology specification documented and rendered from an already
/// collected source file of `project`.
pub(crate) struct SpecificationBuild<'a> {
    pub(crate) dataset:      &'a Dataset,
    pub(crate) writer:       &'a GraphWriter,
    pub(crate) project:      &'a str,
    pub(crate) target:       &'a NamedNode,
    /// The processor that collected the ontology source file.
    pub(crate) collector:    &'a NamedNode,
    /// The files of the ontology, whose prefixes shorten its terms where the
    /// ontology itself prefers none.
    pub(crate) files:        &'a [SourceFile],
    pub(crate) policy:       SourcePolicy<'a>,
    /// Where the embedding website moves the PDF edition, linked from the
    /// edition's pages.
    pub(crate) pdf_link:     Option<String>,
    /// Whether the PDF edition is compiled now.
    pub(crate) pdfs:         Pdfs,
    /// The edition that names the PDF, unless the website moves it.
    pub(crate) edition:      &'a Edition,
    /// Term destinations provided by the website that publishes this edition.
    pub(crate) term_targets: Option<&'a Arc<NamespaceTargets>>,
}

impl SpecificationBuild<'_> {
    /// The publisher of the specification, linking the PDF edition where
    /// the embedding website moves it.
    fn publisher(&self) -> Publisher {
        let publisher = Publisher::new(self.dataset.clone())
            .with_edition(self.edition.clone())
            .with_pdfs(self.pdfs);
        let publisher = match self.term_targets {
            Some(targets) => publisher.with_term_targets(targets.clone()),
            None => publisher,
        };
        match &self.pdf_link {
            Some(href) => publisher.with_pdf_link(href.clone()),
            None => publisher,
        }
    }

    /// Document the ontology's terms for the target, then render the target
    /// into a staging directory.
    pub(crate) async fn render(&self) -> Result<RenderedSpecification> {
        let Self {
            dataset,
            writer,
            project,
            target,
            collector,
            files,
            policy,
            pdf_link: _,
            pdfs: _,
            edition: _,
            term_targets,
        } = *self;
        let snapshot = dataset.snapshot_for(project).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        ensure!(
            view.renderer(target).await?.as_str() == "specification",
            "ontologySource requires a specification target"
        );
        let scope = view.node(target, "scope").await?;
        let profile = view.node(target, "profile").await?;
        let source_snapshot = dataset
            .snapshot_for_processor(project, collector.as_str())
            .await?;
        let source_view =
            RevisionView::new(dataset.clone(), source_snapshot.clone());
        let pattern = source_view.pattern(
            "?ontology a <http://www.w3.org/2002/07/owl#Ontology>",
            0,
        );
        let mut ontologies = dataset
            .select(format!(
                "SELECT DISTINCT ?ontology WHERE {{ {pattern} }}"
            ))
            .await?;
        let row = ontologies.next().await?.ok_or_else(|| {
            anyhow::anyhow!("ontology source has no owl:Ontology declaration")
        })?;
        let Term::NamedNode(ontology) = &row["ontology"] else {
            anyhow::bail!("ontology requires a named identity")
        };
        ensure!(
            ontologies.next().await?.is_none(),
            "ontology specification requires one ontology declaration"
        );
        let prefixes = Arc::new(
            policy
                .bindings(&source_view, ontology)
                .await?
                .read_declarations(dataset, &source_view)
                .await?
                .with_missing_prefixes(
                    &SourcePrefixes::read(
                        files.iter().map(|file| (file.path(), file.name())),
                        PrefixLimit::HIGHEST,
                    )
                    .await?,
                )
                .into_map(),
        );
        let mut groups = Vec::new();
        let mut known = HashSet::new(); // bounded: coordinated resource and identity-byte budgets.
        let mut identity_bytes = 0usize;
        let defined = DefinedTerms::read(&source_view, ontology).await?;
        for (kind, title, terms) in [
            ("Class", "Classes", defined.classes),
            (
                "ObjectProperty",
                "Object properties",
                defined.object_properties,
            ),
            (
                "DatatypeProperty",
                "Datatype properties",
                defined.datatype_properties,
            ),
        ] {
            for subject in &terms {
                known.insert(subject.clone());
                identity_bytes += subject.as_str().len();
                ensure!(
                    known.len() <= grapharch_core::family_limits::FAMILY_RESOURCES &&
                        identity_bytes <=
                            grapharch_core::family_limits::REFERENCE_INDEX_BYTES,
                    "ontology specification exceeds coordinated resource or \
                     identity-byte budget"
                );
            }
            groups.push((kind, title, terms));
        }
        ensure!(
            !known.is_empty(),
            "ontology specification has no defined terms"
        );
        let collected_snapshot =
            dataset.snapshot_document_input_for(project).await?;
        let collected_view =
            RevisionView::new(dataset.clone(), collected_snapshot.clone());
        let external =
            dependencies::selected(dataset, &collected_view, &scope, &known)
                .await?;
        let attribution =
            dependencies::sources(dataset, &collected_view, &external).await?;
        let external_set: HashSet<_> = external.iter().cloned().collect();
        known.extend(external.iter().cloned());
        if !external.is_empty() {
            groups.push(("ReusedVocabulary", "Reused vocabulary", external));
        }
        let known = Arc::new(known);
        let owner = identity("ontology-bindings", &[project, target.as_str()]);
        let mut stream = writer
            .begin(
                project,
                owner.as_str(),
                target.as_str(),
                &format!("ontology-spec-v2:{snapshot}"),
            )
            .await?;
        let contribution = identity("contribution", &[
            project,
            owner.as_str(),
            target.as_str(),
        ]);
        let mut write = vec![
            q(&owner, "type", term("Processor")),
            q(&contribution, "type", term("Contribution")),
            q(&contribution, "project", NamedNode::new(project)?),
            q(&contribution, "processor", owner.clone()),
            q(
                &contribution,
                "source",
                Literal::new_simple_literal(target.as_str()),
            ),
            q(
                &contribution,
                "revision",
                Literal::new_simple_literal(format!(
                    "ontology-spec-v2:{snapshot}"
                )),
            ),
        ];
        for (position, (kind, title, property)) in [
            (
                "abstract",
                "Abstract",
                "http://purl.org/dc/terms/description",
            ),
            (
                "status",
                "Status of This Document",
                "http://www.w3.org/2004/02/skos/core#scopeNote",
            ),
            (
                "section",
                "Model and conformance",
                "http://www.w3.org/2000/01/rdf-schema#comment",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(body) = policy
                .front_matter(&source_view, ontology, kind, property)
                .await?
            else {
                continue;
            };
            let subject =
                identity("ontology-introduction", &[target.as_str(), title]);
            let fragment = identity("ontology-introduction-fragment", &[
                subject.as_str(),
            ]);
            placement(
                &mut write,
                target,
                &profile,
                &subject,
                title,
                kind,
                position as u32,
            );
            write.extend([
                q(&scope, "include", subject.clone()),
                q(&subject, "fragment", fragment.clone()),
                q(&fragment, "type", term("Fragment")),
                q(&fragment, "subject", subject),
                q(
                    &fragment,
                    "body",
                    Literal::new_simple_literal(body),
                ),
                q(
                    &fragment,
                    "format",
                    Literal::new_simple_literal("text/markdown"),
                ),
                q(&fragment, "contribution", contribution.clone()),
            ]);
        }
        let class_diagrams =
            ClassDiagrams::for_profile(&view, &profile).await?;
        let anchors = grapharch_core::stable_route::TermAnchors::new(
            Some(ontology),
            groups.iter().flat_map(|(_, _, terms)| terms.iter()),
        );
        for (position, (kind, title, terms)) in groups.into_iter().enumerate() {
            let component =
                identity("ontology-group", &[target.as_str(), kind]);
            placement(
                &mut write,
                target,
                &profile,
                &component,
                title,
                "section",
                position as u32 + 3,
            );
            for (order, subject) in terms.into_iter().enumerate() {
                let documentor = AnnotatedTermDocumentor::new(
                    dataset.clone(),
                    if external_set.contains(&subject) {
                        collected_snapshot.clone()
                    } else {
                        source_snapshot.clone()
                    },
                    project,
                    subject.clone(),
                    "en",
                    prefixes.clone(),
                    known.clone(),
                )?
                .with_class_diagrams(class_diagrams.clone());
                let documentor = match term_targets {
                    Some(pages) => {
                        documentor.with_property_links(pages.clone())
                    },
                    None => documentor,
                };
                let documentor = if external_set.contains(&subject) ||
                    matches!(policy, SourcePolicy::Discovered { .. })
                {
                    documentor.with_source_annotations()
                } else {
                    documentor
                };
                let documentor = if external_set.contains(&subject) {
                    documentor.with_foreign_term()
                } else {
                    documentor.with_ontology_context(ontology.clone())
                };
                documentor.document(writer).await?;
                if let Some(sources) = attribution.get(&subject) {
                    write.extend(dependencies::attribution(
                        target,
                        &component,
                        &contribution,
                        &subject,
                        sources,
                        order as u32 * 2 + 1,
                    ));
                }
                if matches!(policy, SourcePolicy::Discovered { .. }) {
                    let anchor = anchors
                        .get(&subject)
                        .expect("specification term has an anchor");
                    write.push(q(
                        &documentor.fragment_id(),
                        "nativeAnchor",
                        Literal::new_simple_literal(anchor.as_str()),
                    ));
                }
                write.extend([
                    q(&scope, "include", subject),
                    q(&component, "fragment", documentor.fragment_id()),
                    q(
                        &documentor.fragment_id(),
                        "order",
                        Literal::from(order as u32 * 2),
                    ),
                ]);
            }
        }
        for quad in write {
            stream.write(quad).await?;
        }
        stream.complete().await?;
        let revision =
            Assembler::new(dataset.clone()).assemble(project).await?;
        let plan = TargetPlanner::new(dataset.clone(), revision)
            .resolve(project, target, writer)
            .await?;
        let stage = tempfile::tempdir()?;
        let PublishOutcome::Published(publication) =
            Box::pin(self.publisher().render(&plan, stage.path())).await?
        else {
            anyhow::bail!("ontology specification publication was superseded")
        };
        let archive = stage.path().join("documentation.nq");
        dataset.export(archive.clone()).await?;
        Ok(RenderedSpecification {
            directory: publication.directory,
            files: publication.manifest.files,
            archive,
            snapshot: dataset.snapshot().await?,
            _stage: stage,
        })
    }
}
