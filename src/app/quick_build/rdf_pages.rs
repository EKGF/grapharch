//! The quick RDF reference: one page per collected RDF file, documenting the
//! named typed subjects it contributes first, at the file's one home.
use {
    super::{
        data_chapter::ConfiguredSpecifications,
        discover::Inventory,
        document::label,
        generated_names::GeneratedNames,
        model_routes::{ModelRoutes, QualifiedSlug},
        ontology_home::{OntologyHome, Readiness, Republished, WrittenPage},
        ontology_membership::{OntologyMembership, PageNote},
        ontology_provenance::ProvenanceDecisions,
        permalinks::Permalinks,
        rdf_things::RdfThings,
    },
    crate::app::website::ComposedHome,
    anyhow::{Result, ensure},
    grapharch_class_diagram::ClassDiagrams,
    grapharch_collectors_markdown::GeneratedMarkdownFiles,
    grapharch_core::{
        dataset::{Dataset, Stage, identity},
        distribution_kind::DistributionKind,
        namespace::term,
        site_issue::SiteIssue,
        stable_route::SourcePath,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentor_support::{
        namespace_bindings::NamespaceBindings,
        quads::{quad, title_quad},
        source_prefixes::SourcePrefixes,
    },
    grapharch_documentors_pages::{
        datasets::route,
        file_homes::{FileHomes, Placement},
        file_labels::FileLabels,
    },
    grapharch_documentors_rdf::{
        AliasPage,
        CollectedFile,
        ForeignTerms,
        ModelIndexes,
        ModelKind,
        PageHome,
        RdfPageLimits,
        RdfSource,
        RdfSources,
        ReferenceLimits,
        Topics,
        WrittenThings,
    },
    grapharch_documentors_things::{Output, Room, ThingPages, ThingTexts},
    oxrdf::{Literal, NamedNode},
    std::{
        collections::{BTreeMap, BTreeSet, HashSet},
        sync::Arc,
    },
};

/// Who selects the reference's subjects and reports those it omits.
const REFERENCE_PROCESSOR: &str = "urn:grapharch:quick-reference-subjects";

/// Everything shared by the pages of one build.
struct Context<'a> {
    dataset:        &'a Dataset,
    writer:         &'a GraphWriter,
    project:        &'a NamedNode,
    snapshot:       NamedNode,
    known:          Arc<HashSet<NamedNode>>,
    /// The terms the sources use from vocabularies they don't contain.
    foreign:        ForeignTerms,
    prefixes:       Arc<std::collections::BTreeMap<String, String>>,
    class_diagrams: ClassDiagrams,
    homes:          FileHomes,
    datasets:       FileLabels,
    vocabularies:   FileLabels,
    /// Specification decisions for this build’s discovered ontologies.
    specifications: BTreeMap<String, Readiness>,
    /// The route of each ontology, shape, taxonomy and permalinked page.
    routes:         ModelRoutes,
    /// Which ontology each file of Data → Ontologies belongs to.
    membership:     OntologyMembership,
    /// Which ontologies are vendored copies of known vocabularies.
    provenance:     ProvenanceDecisions,
    /// The pages of the instances that have one.
    things:         ThingPages,
}

/// The pages of the files as they are written.
struct Files {
    models:     ModelIndexes,
    // bounded: one per ontology page, within the model index budget.
    ontologies: Vec<OntologyHome>,
    // bounded: one per collected RDF file.
    written:    Vec<WrittenPage>,
    limits:     RdfPageLimits,
}

/// The pages one build wrote for its RDF files.
pub(super) struct RdfPages {
    /// The ontology pages, for their summaries and specifications.
    pub(super) ontologies: Vec<OntologyHome>,
    /// Whether any file contributed a named typed subject of its own.
    pub(super) documented: bool,
    /// What each file page says of the ontologies it belongs to.
    pub(super) notes:      Vec<PageNote>,
    /// The subjects each page shows, to settle once the rest of the website
    /// is written.
    pub(super) limits:     RdfPageLimits,
}

pub(super) async fn rdf_pages(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &NamedNode,
    inventory: &Inventory,
    class_diagrams: ClassDiagrams,
    specified: &ConfiguredSpecifications,
    limits: ReferenceLimits,
) -> Result<RdfPages> {
    let snapshot = dataset
        .snapshot_document_input_for(project.as_str())
        .await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    let RdfSources { mut sources, omitted } = RdfSource::read_all(
        dataset,
        project,
        inventory
            .files
            .iter()
            .filter(|path| super::discover::rdf(path))
            .map(|path| {
                Ok(CollectedFile {
                    file:     inventory.file(path),
                    relative: inventory.relative(path)?,
                })
            })
            .collect::<Result<_>>()?,
        ComposedHome::exists(&view).await?,
        limits.subjects,
    )
    .await?;
    if let Some(issue) = limits.subjects.omission(omitted, project) {
        report(writer, project, &snapshot, issue).await?;
    }
    let bindings = NamespaceBindings::well_known()
        .read_preferred(dataset, &view)
        .await?
        .read_declarations(dataset, &view)
        .await?
        .with_source_prefixes(
            &SourcePrefixes::read(
                sources.iter().map(|source| {
                    (source.file.path(), source.relative.as_str())
                }),
                limits.prefixes,
            )
            .await?,
        );
    // A conflicting prefix binds nothing; each conflict is a quality issue.
    super::prefix_issues::record(
        writer,
        project,
        &snapshot,
        bindings.conflicts(),
    )
    .await?;
    let prefixes = Arc::new(bindings.into_map());
    let mut homes =
        super::file_placement::decide(&view, project, &sources).await?;
    let ontologies = term("OntologiesSection");
    let membership = OntologyMembership::read(
        dataset,
        project,
        &sources,
        &homes,
        &ontologies,
    )
    .await?;
    let provenance = ProvenanceDecisions::decide(
        dataset,
        writer,
        project,
        &sources,
        &membership,
    )
    .await?;
    let vendored = provenance.vendored_files(&sources, &membership);
    // A vendored ontology's files live under Vendored ontologies.
    for relative in &vendored {
        homes.rehome(relative, ModelKind::VendoredOntology.section())?;
    }
    let mut files = inventory
        .files
        .iter()
        .map(|path| Ok((inventory.relative(path)?, inventory.file(path))))
        .collect::<Result<BTreeMap<_, _>>>()?; // bounded: the discovery source budget.
    // Definitions can name a source that discovery passes over, such as one in
    // a directory whose name starts with an underscore.
    for path in homes.paths() {
        if !files.contains_key(path) {
            let file = inventory.file(&inventory.root.join(path));
            files.insert(path.to_owned(), file);
        }
    }
    homes
        .write(
            writer,
            project,
            &files,
            &format!("file-homes-v2:{snapshot}"),
        )
        .await?;
    // bounded: one decision per discovered ontology.
    let declared = grapharch_core::specs::Specifications::read(&view).await?;
    let mut specifications = BTreeMap::new();
    for source in &sources {
        let Some((ModelKind::Ontology, Some(ontology))) = &source.model else {
            continue;
        };
        if !source.has_subjects() ||
            !matches!(
                homes.placement(&source.relative),
                Some(Placement::Model(_))
            ) ||
            (!provenance.publishes() &&
                vendored.contains(&source.relative.as_str()))
        {
            continue;
        }
        let readiness = Readiness::discover(
            &source.view,
            ontology,
            &view,
            &source.relative,
            specified
                .route(&source.relative)
                .or_else(|| declared.ontology_route(ontology)),
        )
        .await?;
        specifications.insert(source.relative.clone(), readiness);
    }
    let foreign = ForeignTerms::read(dataset, &view).await?;
    let linked: BTreeSet<String> = if provenance.publishes() {
        BTreeSet::new()
    } else {
        vendored.iter().map(|file| (*file).to_owned()).collect()
    }; // bounded: one per collected RDF file.
    drop(vendored);
    for source in &mut sources {
        // A linked vendored copy's terms are documented by its official
        // specification, and those of a configured specification by the
        // documentors of its configuration.
        if linked.contains(&source.relative) ||
            specified.documents(&source.relative, &membership)
        {
            source.leave_all();
            continue;
        }
        match specification(&specifications, &membership, source) {
            Some((Readiness::Ready(_), ontology)) => {
                source.leave_to_specification(&ontology, &foreign).await?;
            },
            Some((Readiness::Configured(_), _)) => source.leave_all(),
            Some((Readiness::Gap(_), _)) | None => (),
        }
    }
    // A vendored ontology's terms link to its official specification,
    // unless the site republishes it: then they link to the copy.
    // Links between reference pages lead only to subjects a page here
    // documents: not to terms other collectors contributed, nor to those a
    // specification documents instead.
    let page_limits = RdfPageLimits::new(limits.capacity, sources.iter());
    let things = RdfThings {
        dataset,
        project,
        view: &view,
        prefixes: &prefixes,
        capacity: limits.capacity,
    }
    .plan(&sources)
    .await?;
    let known = page_limits.linked().clone();
    let routes = ModelRoutes::read(
        &sources,
        Permalinks::read(&view, inventory, project, &sources).await?,
        &GeneratedNames::new(&specifications, &declared),
    )
    .await?;
    let mut context = Context {
        dataset,
        writer,
        project,
        known,
        foreign,
        prefixes,
        class_diagrams,
        datasets: FileLabels::read(&view, homes.datasets()).await?,
        vocabularies: FileLabels::read(&view, homes.in_section(&ontologies))
            .await?,
        homes,
        snapshot,
        specifications,
        routes,
        membership,
        provenance,
        things,
    };
    let again = page_limits.again();
    let mut files = context.files(&sources, page_limits).await?;
    let stated = dataset.snapshot_collected_for(project.as_str()).await?;
    let mut things = std::mem::take(&mut context.things);
    let room = files.limits.left();
    let (texts, crowded) = context.texts(&mut things, &stated, room).await?;
    context.things = things;
    if crowded {
        // The pages of the files count the things that lost theirs.
        files = context.files(&sources, again).await?;
    }
    let Files {
        models,
        mut ontologies,
        written,
        limits: page_limits,
    } = files;
    models
        .write(writer, project, &GeneratedMarkdownFiles)
        .await?;
    let things = context.things(&texts, &stated, room).await?;
    // Each issue is reported against the page of the file it is about.
    let issues = context
        .routes
        .issues()
        .iter()
        .chain(context.membership.issues())
        .chain(specified.issues())
        .map(|issue| {
            let page = issue
                .file()
                .and_then(|file| {
                    sources.iter().find(|source| source.relative == file)
                })
                .map_or_else(|| project.clone(), |source| source.page(project));
            (issue.clone(), page)
        })
        .chain(things)
        .collect::<Vec<_>>(); // bounded: a few per collected RDF file.
    SiteIssue::record(
        grapharch_core::site_issue::IssueRecorder::RdfPages,
        &issues,
        dataset,
        writer,
        project.as_str(),
    )
    .await?;
    let notes = context.membership.attach(&mut ontologies, &written);
    let page_limits = page_limits.with_things(WrittenThings {
        pages: context.things,
        texts,
        stated,
        prefixes: context.prefixes,
        known: context.known,
        foreign: context.foreign,
    });
    Ok(RdfPages {
        ontologies,
        documented: sources.iter().any(RdfSource::has_subjects),
        notes,
        limits: page_limits,
    })
}

/// The specification decision for the ontology that `source` belongs to, its
/// own or its parent's, and that ontology.
fn specification<'a>(
    specifications: &'a BTreeMap<String, Readiness>,
    membership: &OntologyMembership,
    source: &RdfSource,
) -> Option<(&'a Readiness, NamedNode)> {
    let (file, ontology) = match membership.parent(&source.relative) {
        Some(parent) => (&parent.relative, &parent.ontology),
        None => {
            let (_, ontology) = source.model.as_ref()?;
            (&source.relative, ontology.as_ref()?)
        },
    };
    Some((specifications.get(file)?, ontology.clone()))
}

/// Retain `issue`, observed while selecting the reference's subjects.
async fn report(
    writer: &GraphWriter,
    project: &NamedNode,
    snapshot: &NamedNode,
    issue: grapharch_core::diagnostics::Diagnostic,
) -> Result<()> {
    let mut stream = writer
        .begin_stage(
            project.as_str(),
            REFERENCE_PROCESSOR,
            project.as_str(),
            snapshot.as_str(),
            Stage::Document,
        )
        .await?;
    let observer = grapharch_core::diagnostic_graph::Observer {
        project:   project.as_str(),
        processor: REFERENCE_PROCESSOR,
        source:    project.as_str(),
    };
    if let Err(error) = observer.contribute(&mut stream, project, issue).await {
        stream.abort().await?;
        return Err(error);
    }
    stream.complete().await
}

impl Context<'_> {
    /// Write the page of each file with subjects within `limits`.
    async fn files(
        &self,
        sources: &[RdfSource],
        limits: RdfPageLimits,
    ) -> Result<Files> {
        let mut files = Files {
            models: ModelIndexes::default(),
            ontologies: Vec::new(),
            written: Vec::new(),
            limits,
        };
        for source in sources.iter().filter(|source| source.has_page()) {
            let (ontology, page) = self
                .write(source, &mut files.models, &mut files.limits)
                .await?;
            files.ontologies.extend(ontology);
            files.written.push(page);
        }
        Ok(files)
    }

    /// Write the texts about `things`, for which the pages of files leave
    /// `room`. Returns whether some things lost their page for want of it.
    async fn texts(
        &self,
        things: &mut ThingPages,
        stated: &NamedNode,
        room: Room,
    ) -> Result<(ThingTexts, bool)> {
        let foreign = |iri: &NamedNode| self.foreign.contains(iri);
        let output = self.output(stated, room, &foreign);
        let mut texts = output.texts(things).await?;
        let crowded = output.crowd_out(things, &mut texts).await?;
        output.fit(things, &mut texts).await?;
        Ok((texts, crowded))
    }

    /// Write the pages of things, which show `texts`, and return the limits
    /// they reached.
    async fn things(
        &self,
        texts: &ThingTexts,
        stated: &NamedNode,
        room: Room,
    ) -> Result<Vec<(SiteIssue, NamedNode)>> {
        let foreign = |iri: &NamedNode| self.foreign.contains(iri);
        let output = self.output(stated, room, &foreign);
        let limits = output.write(&self.things, texts).await?;
        Ok(limits
            .into_iter()
            .map(|limit| {
                (
                    SiteIssue::LimitedThings(limit),
                    self.project.clone(),
                )
            })
            .chain(output.unlabelled(&self.things))
            .collect())
    }

    /// What writes the things.
    fn output<'b>(
        &'b self,
        stated: &'b NamedNode,
        room: Room,
        foreign: &'b (dyn Fn(&NamedNode) -> bool + Send + Sync),
    ) -> Output<'b> {
        Output {
            dataset: self.dataset,
            writer: self.writer,
            project: self.project,
            snapshot: stated,
            prefixes: &self.prefixes,
            known: &self.known,
            foreign,
            markdown: &GeneratedMarkdownFiles,
            room,
        }
    }

    /// Whether `relative` belongs to a vendored ontology the site links
    /// rather than republishes.
    fn linked_vendored(&self, relative: &str) -> bool {
        !self.provenance.publishes() && self.vendored(relative)
    }

    /// Whether `relative` belongs to a vendored ontology.
    fn vendored(&self, relative: &str) -> bool {
        self.provenance.vendored(relative) ||
            self.membership.parent(relative).is_some_and(|parent| {
                self.provenance.vendored(&parent.relative)
            })
    }

    /// The page title of `source` at its placement.
    async fn title(
        &self,
        source: &RdfSource,
        placement: &Placement,
    ) -> Result<String> {
        let root = match (placement, &source.model) {
            (Placement::Dataset, _) => {
                return Ok(self.datasets.label(&source.relative).to_owned())
            },
            (Placement::Model(_), Some((_, None))) => {
                return Ok(self.vocabularies.label(&source.relative).to_owned())
            },
            (Placement::Model(_), Some((_, Some(root)))) => Some(root),
            _ => source.documented().next(),
        };
        Ok(match root {
            Some(root) => label(&source.view, root).await?,
            None => None,
        }
        // A file without a title is labelled by its file name, as the
        // untitled datasets and vocabularies are.
        .unwrap_or_else(|| {
            source
                .file
                .path()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        }))
    }

    /// The informational issue of a page whose slug took a hash.
    fn slug_issue(
        &self,
        page: &NamedNode,
        relative: &str,
        qualified: &QualifiedSlug,
    ) -> Result<Vec<oxrdf::Quad>> {
        let context = grapharch_core::diagnostic_graph::Context {
            graph:     NamedNode::new_unchecked("urn:grapharch:quality"),
            id:        page.clone(),
            project:   self.project.clone(),
            about:     qualified.root.clone(),
            revision:  self.snapshot.clone(),
            processor: NamedNode::new_unchecked(
                "urn:grapharch:quick-rdf-pages",
            ),
            source:    relative.to_owned(),
        };
        let diagnostic = grapharch_core::diagnostics::Diagnostic::new(
            grapharch_core::diagnostics::Severity::Info,
            QualifiedSlug::CODE.to_owned(),
            qualified.message(),
            relative,
        );
        let job = identity("ontology-slug-quality", &[
            page.as_str(),
            self.snapshot.as_str(),
        ]);
        Ok(
            grapharch_core::diagnostic_graph::quads(
                &context,
                job.as_str(),
                &[diagnostic],
            )?
            .into_iter()
            .filter(|quad| quad.predicate != term("issueCount"))
            .collect(),
        )
    }

    /// Write the file's page; an ontology's page is returned for its
    /// summary and specification.
    async fn write(
        &self,
        source: &RdfSource,
        models: &mut ModelIndexes,
        limits: &mut RdfPageLimits,
    ) -> Result<(Option<OntologyHome>, WrittenPage)> {
        let relative = source.relative.as_str();
        let placement = self
            .homes
            .placement(relative)
            .expect("every RDF page has a home")
            .clone();
        let page = source.page(self.project);
        let title = self.title(source, &placement).await?;
        let (route, mut facts) = match &placement {
            Placement::HomePage => {
                ensure!(
                    !self.routes.pinned(relative),
                    "{relative} is the home page and cannot take a \
                     ga:permalink"
                );
                (String::new(), Vec::new())
            },
            Placement::Model(section)
                if let Some(parent) = self.membership.parent(relative) =>
            {
                // A member file sits beneath its ontology's page.
                (
                    match self.routes.pinned_route(relative) {
                        Some(pinned) => pinned.to_owned(),
                        None => {
                            format!(
                                "{}{}",
                                self.routes
                                    .route(&parent.relative)
                                    .expect("every ontology has a route"),
                                SourcePath::new(relative)?.as_str()
                            )
                        },
                    },
                    vec![
                        quad(&page, "section", section.clone()),
                        quad(&page, "parentTopic", parent.page.clone()),
                    ],
                )
            },
            Placement::Model(_) => {
                let (kind, _) = source.model.as_ref().expect("a model");
                (
                    self.routes
                        .route(relative)
                        .expect("every model file has a route")
                        .to_owned(),
                    match self.provenance.of(relative) {
                        Some(provenance) if provenance.is_vendored() => {
                            models.add_vendored(
                                self.project,
                                &page,
                                (&title, relative),
                                provenance,
                                self.provenance.publishes(),
                            )?
                        },
                        _ => {
                            models.add(
                                self.project,
                                *kind,
                                &page,
                                (&title, relative),
                                source.subject_count(),
                            )?
                        },
                    }
                    .to_vec(),
                )
            },
            Placement::Dataset => {
                (
                    match self.routes.route(relative) {
                        Some(pinned) => pinned.to_owned(),
                        None => route::of(relative)?,
                    },
                    vec![
                        quad(&page, "section", term("DatasetsSection")),
                        // Its page is beneath that of the RDF data files.
                        quad(
                            &page,
                            "parentTopic",
                            DistributionKind::RdfData
                                .page(self.project.as_str()),
                        ),
                        quad(&page, "type", term("DatasetPage")),
                    ],
                )
            },
            Placement::Schema => unreachable!("RDF files are not schemas"),
        };
        if matches!(
            (&placement, &source.model),
            (
                Placement::Model(_),
                Some((ModelKind::Ontology, Some(_)))
            )
        ) && source.has_subjects() &&
            !self.linked_vendored(relative)
        {
            // The website publishes the ontology's file, as collected, and
            // its other serializations beside its page.
            facts.push(quad(
                &page,
                "ontologyDownloadSource",
                identity("quick-source", &[self.project.as_str(), relative]),
            ));
        }
        if matches!(placement, Placement::Model(_)) &&
            let Some(resolver) = self.routes.resolver(relative)
        {
            // Other websites link the ontology by its IRI alone.
            facts.push(quad(
                &page,
                "routeAlias",
                Literal::new_simple_literal(resolver),
            ));
        }
        if !route.is_empty() {
            facts.push(quad(
                &page,
                "navigationHint",
                Literal::new_simple_literal(relative),
            ));
        }
        // The page of a file that only repeats subjects lists its things.
        let repeated = if source.has_subjects() {
            None
        } else {
            self.things.list(source.all_instances(), source.directory())
        };
        let revision = repeated.as_ref().map_or_else(
            || self.snapshot.clone(),
            |list| list.revision(&self.snapshot),
        );
        let mut stream = self
            .writer
            .begin_stage(
                self.project.as_str(),
                "urn:grapharch:quick-rdf-pages",
                relative,
                revision.as_str(),
                Stage::Document,
            )
            .await?;
        let result: Result<()> = async {
            if !source.has_subjects() {
                AliasPage {
                    project: self.project,
                    path:    relative,
                    title:   &title,
                    route:   &route,
                    owners:  &source.aliases,
                    things:  repeated.as_ref(),
                }
                .write(&mut stream, &GeneratedMarkdownFiles)
                .await?;
            } else {
                for q in [
                    quad(&page, "type", term("Page")),
                    title_quad(&page, &title),
                    quad(
                        &page,
                        "sourcePath",
                        Literal::new_simple_literal(relative),
                    ),
                    quad(
                        &page,
                        "route",
                        Literal::new_simple_literal(&route),
                    ),
                    // A member file is reached from its ontology's
                    // Overview, not from a sidebar entry of its own.
                    quad(
                        &page,
                        "navigationHidden",
                        Literal::from(
                            self.membership.parent(relative).is_some(),
                        ),
                    ),
                ] {
                    stream.write(q).await?;
                }
                stream
                    .write(quad(&page, "navigationOrder", Literal::from(500)))
                    .await?;
            }
            // The page carries the file, its metadata and the subjects that
            // no specification documents.
            if source.documented().next().is_some() {
                Topics {
                    dataset:        self.dataset,
                    writer:         self.writer,
                    project:        self.project,
                    snapshot:       &self.snapshot,
                    known:          &self.known,
                    foreign:        &self.foreign,
                    prefixes:       &self.prefixes,
                    class_diagrams: &self.class_diagrams,
                    home:           &PageHome {
                        page:    page.clone(),
                        title:   title.clone(),
                        route:   route.clone(),
                        section: facts
                            .iter()
                            .find(|fact| fact.predicate == term("section"))
                            .map(|fact| fact.object.clone()),
                    },
                    things:         &self.things,
                }
                .write(source, limits)
                .await?;
            }
            for fact in facts {
                stream.write(fact).await?;
            }
            if let Some(qualified) = self.routes.qualified(relative) {
                for quad in self.slug_issue(&page, relative, qualified)? {
                    stream.write(quad).await?;
                }
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await?;
        let written = WrittenPage {
            file:     source.file.clone(),
            relative: relative.to_owned(),
            view:     source.view.clone(),
            page:     page.clone(),
            declares: matches!(source.model, Some((_, Some(_)))),
        };
        let home = match (&placement, &source.model) {
            (
                Placement::Model(_),
                Some((ModelKind::Ontology, Some(ontology))),
            ) if source.has_subjects() && !self.linked_vendored(relative) => {
                Some(OntologyHome {
                    file: source.file.clone(),
                    relative: relative.to_owned(),
                    view: source.view.clone(),
                    ontology: ontology.clone(),
                    readiness: self
                        .specifications
                        .get(relative)
                        .expect(
                            "a published Data ontology has a specification \
                             decision",
                        )
                        .clone(),
                    page,
                    slug: self
                        .routes
                        .ontology_slug(relative)
                        .expect("an ontology page has a slug")
                        .clone(),
                    title,
                    members: Vec::new(),
                    republished: self
                        .provenance
                        .of(relative)
                        .and_then(Republished::of),
                })
            },
            _ => None,
        };
        Ok((home, written))
    }
}
