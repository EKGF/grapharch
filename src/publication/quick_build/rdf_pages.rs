//! The quick RDF reference: one page per collected RDF file, documenting the
//! named typed subjects it contributes first, at the file's one home.
use {
    super::{
        discover::Inventory,
        document::{has_home, label},
        ontology_home::OntologyHome,
        quads::{quad, title_quad},
        rdf_models::{ModelIndexes, ModelKind},
        rdf_sources::RdfSource,
    },
    crate::publication::{
        dataset::{Dataset, Stage, identity},
        document::{
            class_diagram::ClassDiagrams,
            datasets::route,
            file_homes::{FileHomes, Placement},
            file_labels::FileLabels,
            namespace_bindings::NamespaceBindings,
        },
        term,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, ensure},
    oxrdf::{Literal, NamedNode, Term},
    std::{collections::HashSet, sync::Arc},
};

/// Everything shared by the pages of one build.
struct Context<'a> {
    dataset:        &'a Dataset,
    writer:         &'a GraphWriter,
    project:        &'a NamedNode,
    snapshot:       NamedNode,
    known:          Arc<HashSet<NamedNode>>,
    prefixes:       Arc<std::collections::BTreeMap<String, String>>,
    class_diagrams: ClassDiagrams,
    homes:          FileHomes,
    datasets:       FileLabels,
    vocabularies:   FileLabels,
}

pub(super) async fn rdf_pages(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &NamedNode,
    inventory: &Inventory,
    has_code: bool,
    class_diagrams: ClassDiagrams,
) -> Result<Vec<OntologyHome>> {
    let snapshot = dataset
        .snapshot_document_input_for(project.as_str())
        .await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    let known = Arc::new(known_subjects(dataset, &view).await?);
    let prefixes = Arc::new(
        NamespaceBindings::well_known()
            .read_declarations(dataset, &view)
            .await?
            .into_map(),
    );
    let sources = RdfSource::read_all(
        dataset,
        project,
        inventory,
        has_home(dataset, &view).await?,
    )
    .await?;
    let homes = super::file_placement::decide(&view, project, &sources).await?;
    homes
        .write(
            writer,
            project,
            &format!("file-homes-v1:{snapshot}"),
        )
        .await?;
    let ontologies = term("OntologiesSubsection");
    let context = Context {
        dataset,
        writer,
        project,
        known,
        prefixes,
        class_diagrams,
        datasets: FileLabels::read(&view, homes.datasets()).await?,
        vocabularies: FileLabels::read(&view, homes.in_subsection(&ontologies))
            .await?,
        homes,
        snapshot,
    };
    let mut models = ModelIndexes::default();
    // bounded: one per ontology page, within the model index budget.
    let mut ontologies = Vec::new();
    for source in sources.iter().filter(|source| source.has_page()) {
        ontologies.extend(context.write(source, &mut models).await?);
    }
    models.write(writer, project).await?;
    ensure!(
        sources.iter().any(RdfSource::has_subjects) ||
            has_code ||
            inventory
                .files
                .iter()
                .any(|path| path.extension().is_some_and(|ext| ext == "md")),
        "no named typed RDF resources, Markdown pages or Rust source found; \
         select supported documentation sources"
    );
    Ok(ontologies)
}

/// Every named typed subject, for links between reference pages.
async fn known_subjects(
    dataset: &Dataset,
    view: &RevisionView,
) -> Result<HashSet<NamedNode>> {
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?s WHERE {{ {} FILTER(isIRI(?s) && \
             !STRSTARTS(STR(?s), \"urn:grapharch:\")) }} ORDER BY ?s LIMIT \
             20001",
            view.pattern("?s a ?kind", 0)
        ))
        .await?;
    let mut known = HashSet::new(); // bounded: 20,000 named RDF subjects.
    while let Some(row) = rows.next().await? {
        ensure!(
            known.len() < 20_000,
            "quick reference exceeds 20,000 subjects; configure a scoped \
             publication"
        );
        if let Term::NamedNode(subject) = &row["s"] {
            known.insert(subject.clone());
        }
    }
    Ok(known)
}

impl Context<'_> {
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
            _ => source.terms.first().or(source.instances.first()),
        };
        Ok(match root {
            Some(root) => label(&source.view, root).await?,
            None => None,
        }
        .unwrap_or_else(|| {
            source
                .path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .replace(['-', '_'], " ")
        }))
    }

    /// Write the file's page; an ontology's page is returned for its
    /// summary and specification.
    async fn write(
        &self,
        source: &RdfSource,
        models: &mut ModelIndexes,
    ) -> Result<Option<OntologyHome>> {
        let relative = source.relative.as_str();
        let placement = self
            .homes
            .placement(relative)
            .expect("every RDF page has a home")
            .clone();
        let page = source.page(self.project);
        let title = self.title(source, &placement).await?;
        let slug = crate::publication::collect::page::slug(relative);
        let (route, mut facts) = match &placement {
            Placement::HomePage => (String::new(), Vec::new()),
            Placement::Model(_) => {
                let (kind, _) = source.model.as_ref().expect("a model");
                (
                    format!("{}{slug}/", kind.route()),
                    models
                        .add(
                            self.project,
                            *kind,
                            &page,
                            (&title, relative),
                            source.terms.len() + source.instances.len(),
                        )?
                        .to_vec(),
                )
            },
            Placement::Dataset => {
                (route::of(relative)?, vec![
                    quad(
                        &page,
                        "siteSubsection",
                        term("DatasetsSubsection"),
                    ),
                    quad(
                        &page,
                        "parentTopic",
                        identity("datasets-index", &[self.project.as_str()]),
                    ),
                    quad(&page, "type", term("DatasetPage")),
                ])
            },
            Placement::Schema => unreachable!("RDF files are not schemas"),
        };
        if !route.is_empty() {
            facts.push(quad(
                &page,
                "navigationHint",
                Literal::new_simple_literal(relative),
            ));
        }
        let mut stream = self
            .writer
            .begin_stage(
                self.project.as_str(),
                "urn:grapharch:quick-rdf-pages",
                relative,
                self.snapshot.as_str(),
                Stage::Document,
            )
            .await?;
        let result: Result<()> = async {
            if !source.has_subjects() {
                super::aliases::produce(
                    &mut stream,
                    self.project,
                    relative,
                    (&title, &route),
                    &source.aliases,
                )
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
                    quad(&page, "navigationHidden", Literal::from(false)),
                ] {
                    stream.write(q).await?;
                }
                stream
                    .write(quad(&page, "navigationOrder", Literal::from(500)))
                    .await?;
                super::rdf_topics::Topics {
                    dataset:        self.dataset,
                    writer:         self.writer,
                    project:        self.project,
                    snapshot:       &self.snapshot,
                    known:          &self.known,
                    prefixes:       &self.prefixes,
                    class_diagrams: &self.class_diagrams,
                    page:           &page,
                }
                .write(&mut stream, source)
                .await?;
            }
            for fact in facts {
                stream.write(fact).await?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await?;
        Ok(match (&placement, &source.model) {
            (
                Placement::Model(_),
                Some((ModelKind::Ontology, Some(ontology))),
            ) if source.has_subjects() => {
                Some(OntologyHome {
                    path: source.path.clone(),
                    relative: relative.to_owned(),
                    view: source.view.clone(),
                    ontology: ontology.clone(),
                    page,
                    route,
                    title,
                })
            },
            _ => None,
        })
    }
}
