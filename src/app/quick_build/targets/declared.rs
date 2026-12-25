//! The targets a definitions file declares, with the facts that decide where
//! and how each is published.
use {
    anyhow::{Result, bail, ensure},
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        definitions::Renderer,
        namespace::term,
        source_file::SourceRoot,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{NamedNode, Term},
    std::path::{Path, PathBuf},
};

/// Most targets one definitions file may declare.
const MAX_TARGETS: usize = 64;
const DCT_TITLE: &str = "http://purl.org/dc/terms/title";

/// One target registered by a project.
#[derive(Clone, Debug)]
pub(in crate::app::quick_build) struct DeclaredTarget {
    pub(in crate::app::quick_build) project:     NamedNode,
    pub(in crate::app::quick_build) iri:         NamedNode,
    title:                                       Option<String>,
    pub(super) renderer:                         Renderer,
    /// `ga:destination`, relative to the output root.
    pub(in crate::app::quick_build) destination: PathBuf,
    /// The target names the subjects it publishes (`ga:scope`).
    pub(super) scoped:                           bool,
    /// The target is generated from an ontology file (`ga:ontologySource`),
    /// which a website build of the same project publishes beneath it.
    pub(super) sourced:                          bool,
    /// Targets this one declares it contains (`ga:containsTarget`).
    // bounded: MAX_TARGETS.
    pub(super) contains: Vec<NamedNode>,
}

impl DeclaredTarget {
    async fn read(
        view: &RevisionView,
        project: NamedNode,
        iri: NamedNode,
    ) -> Result<Self> {
        let mut titles = Vec::new(); // bounded: MAX_TARGETS language variants.
        let mut rows = view
            .objects_by(&iri, &NamedNode::new_unchecked(DCT_TITLE))
            .await?;
        while let Some(row) = rows.next().await? {
            if let Term::Literal(title) = &row["value"] &&
                titles.len() < MAX_TARGETS
            {
                titles.push(title.value().to_owned());
            }
        }
        titles.sort();
        let mut contains = Vec::new();
        let mut rows = view.objects(&iri, "containsTarget").await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(target) = &row["value"] else {
                bail!("{iri} ga:containsTarget must name an IRI")
            };
            ensure!(
                contains.len() < MAX_TARGETS,
                "{iri} contains more than {MAX_TARGETS} targets"
            );
            contains.push(target.clone());
        }
        Ok(Self {
            title: titles.into_iter().next(),
            renderer: view.renderer(&iri).await?,
            destination: PathBuf::from(view.text(&iri, "destination").await?),
            scoped: matches!(
                view.optional(&iri, "scope").await?,
                Some(Term::NamedNode(_))
            ),
            sourced: view.optional(&iri, "ontologySource").await?.is_some(),
            contains,
            project,
            iri,
        })
    }

    /// The declared title, else the destination.
    pub(in crate::app::quick_build) fn title(&self) -> String {
        self.title
            .clone()
            .unwrap_or_else(|| self.destination.display().to_string())
    }

    /// The websites among `targets` that publish this target beneath them.
    pub(super) fn hosts<'a>(
        &'a self,
        targets: &'a [Self],
    ) -> impl Iterator<Item = &'a Self> {
        targets.iter().filter(|site| {
            self.sourced &&
                self.renderer == Renderer::Specification &&
                site.renderer == Renderer::Website &&
                site.project == self.project
        })
    }
}

/// Every target a definitions file declares, by destination and then IRI, so
/// that a containing target comes before the ones it contains.
#[derive(Debug)]
pub(in crate::app::quick_build) struct DeclaredTargets {
    // bounded: MAX_TARGETS.
    pub(super) targets: Vec<DeclaredTarget>,
}

impl DeclaredTargets {
    /// Read `definitions`, of the source tree `root`, in isolation.
    pub(in crate::app::quick_build) async fn read(
        root: &Path,
        definitions: &Path,
    ) -> Result<Self> {
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let result = RdfFile::new(
            "urn:grapharch:configuration-inspection",
            "urn:grapharch:configuration-inspection",
            SourceRoot::enclosing(root).await?.file(definitions),
        )?
        .collect(&writer)
        .await;
        drop(writer);
        worker.await??;
        result?;
        let view =
            RevisionView::new(dataset.clone(), dataset.snapshot().await?);
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?project ?target WHERE {{ {} }} LIMIT {}",
                view.pattern(
                    &format!(
                        "?project a {} ; {} ?target",
                        term("Project"),
                        term("target")
                    ),
                    0
                ),
                MAX_TARGETS + 1
            ))
            .await?;
        let mut targets = Vec::new();
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(project), Term::NamedNode(target)) =
                (&row["project"], &row["target"])
            else {
                bail!("a ga:Project and its ga:target must be IRIs")
            };
            ensure!(
                targets.len() < MAX_TARGETS,
                "{} declares more than {MAX_TARGETS} targets",
                definitions.display()
            );
            targets.push(
                DeclaredTarget::read(&view, project.clone(), target.clone())
                    .await?,
            );
        }
        ensure!(
            !targets.is_empty(),
            "{} must declare a ga:Project with a ga:target",
            definitions.display()
        );
        targets.sort_by(|a, b| {
            (&a.destination, &a.iri).cmp(&(&b.destination, &b.iri))
        });
        let declared = Self { targets };
        declared.check_places()?;
        Ok(declared)
    }

    pub(in crate::app::quick_build) fn several(&self) -> bool {
        self.targets.len() > 1
    }
}
