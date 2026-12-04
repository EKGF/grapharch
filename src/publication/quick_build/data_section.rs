//! The Data section of a website: the data, schema and RDF files of its
//! source tree, each with one home, and the ontologies among them with their
//! Overview and specification. A zero-configuration build and a configured
//! website build share it, so both have the same Data → Datasets and Data →
//! Ontologies pages.
use {
    super::{
        discover::{self, Inventory},
        ontology_home::OntologyHome,
        ontology_membership::PageNote,
    },
    crate::publication::{
        collect::{Collector, RdfFile},
        dataset::{Dataset, identity},
        document::class_diagram::ClassDiagrams,
        term,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// The data, schema and RDF files of one website's source tree.
pub(crate) struct DataSources {
    inventory: Inventory,
}

/// The ontologies of the Data section, between their pages and their
/// specifications.
pub(crate) struct Ontologies {
    pub(super) homes: Vec<OntologyHome>,
    /// What each file page says of the ontologies it belongs to.
    pub(super) notes: Vec<PageNote>,
}

impl DataSources {
    /// The data and RDF files among a configured website's discovered
    /// sources beneath `root`, without its configuration file `skip`.
    pub(crate) fn configured(
        root: &Path,
        discovered: &[PathBuf],
        skip: Option<&Path>,
    ) -> Self {
        let files = discovered
            .iter()
            .filter(|path| Some(path.as_path()) != skip && discover::rdf(path))
            .cloned()
            .collect();
        Self {
            inventory: Inventory {
                root: root.to_owned(),
                files,
                mkdocs: None,
                mdbook: None,
                python: false,
            },
        }
    }

    /// Whether `path` is collected here rather than as a page or download.
    pub(crate) fn contains(&self, path: &Path) -> bool {
        self.inventory.files.iter().any(|file| file == path)
    }

    /// The distribution and RDF collectors of every file. A file a
    /// configured collector use already reads keeps only its distribution:
    /// collecting it twice would credit its statements to two sources.
    pub(crate) async fn collectors(
        &self,
        dataset: &Dataset,
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Vec<Arc<dyn Collector>>> {
        let configured =
            ConfiguredSpecifications::from_view(dataset, view, project).await?;
        // bounded: the discovery source budget, two collectors per file.
        let mut work: Vec<Arc<dyn Collector>> = Vec::new();
        for path in &self.inventory.files {
            if let Some(data) =
                crate::publication::collect::data_file::DataFile::new(
                    project,
                    &self.inventory.root,
                    path,
                )?
            {
                work.push(Arc::new(data));
            }
            let relative = crate::publication::collect::page::source_path(
                &self.inventory.root,
                path,
            )?;
            if configured.collected.contains(&relative) {
                continue;
            }
            let collector =
                identity("quick-source", &[project.as_str(), &relative]);
            work.push(Arc::new(RdfFile::new(
                project.as_str(),
                collector.as_str(),
                path.clone(),
            )?));
        }
        Ok(work)
    }

    /// Write each RDF file's page at its home; the ontologies are returned
    /// for their specifications.
    pub(crate) async fn document(
        &self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
    ) -> Result<Ontologies> {
        let pages = super::rdf_pages::rdf_pages(
            dataset,
            writer,
            project,
            &self.inventory,
            ClassDiagrams::local(),
            &ConfiguredSpecifications::read(dataset, project).await?,
            super::subject_bound::SubjectBound::default(),
        )
        .await?;
        Ok(Ontologies { homes: pages.ontologies, notes: pages.notes })
    }
}

impl Ontologies {
    /// Whether the Data section has no ontology and no file note.
    pub(crate) fn is_empty(&self) -> bool {
        self.homes.is_empty() &&
            self.notes.iter().all(|note| note.markdown().is_none())
    }

    /// The other files of each ontology, by the path of the file that
    /// declares it.
    pub(crate) fn member_paths(&self) -> BTreeMap<String, Vec<PathBuf>> {
        self.homes
            .iter()
            .filter(|home| home.members.iter().any(|member| !member.declares))
            .map(|home| {
                (
                    home.relative.clone(),
                    home.members
                        .iter()
                        .filter(|member| !member.declares)
                        .map(|member| member.path.clone())
                        .collect(),
                )
            })
            .collect()
    }

    /// Whether a specification may be generated, which names the site as
    /// its publisher.
    pub(crate) fn generates(&self) -> bool { !self.homes.is_empty() }

    /// Summarise each ontology on its page and publish its specification:
    /// the one a configured target already builds from the same file, or
    /// else one generated beneath the ontology's page.
    pub(crate) async fn publish(
        &self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        site: super::ontology_specs::HostSite<'_>,
        declared: &[String],
    ) -> Result<()> {
        let configured = ConfiguredSpecifications::read(dataset, project)
            .await?
            .declaring(declared);
        super::ontology_provenance::ProvenanceDecisions::decide(
            dataset,
            writer,
            project,
            &self.homes,
        )
        .await?;
        super::ontology_specs::publish(
            dataset,
            writer,
            project,
            site,
            &self.homes,
            &self.notes,
            &configured,
        )
        .await
    }
}

/// The specifications a configured project builds with
/// `ga:ontologySource`, by source path relative to the content root, with
/// the route each is published at.
#[derive(Default)]
pub(crate) struct ConfiguredSpecifications {
    routes:    BTreeMap<String, String>,
    /// Files a configured collector use already reads with `ga:source`;
    /// the configuration's own documentors document their subjects.
    collected: BTreeSet<String>,
    /// Files whose specification publication definitions declare; the
    /// Specs section lists that one instead of the generated edition.
    declared:  BTreeSet<String>,
}

impl ConfiguredSpecifications {
    pub(super) async fn read(
        dataset: &Dataset,
        project: &NamedNode,
    ) -> Result<Self> {
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await?,
        );
        Self::from_view(dataset, &view, project).await
    }

    /// The configured specifications and collected files of `view`.
    pub(crate) async fn from_view(
        dataset: &Dataset,
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Self> {
        let mut rows = dataset
            .select(format!(
                "SELECT ?source ?destination WHERE {{ {} }} ORDER BY ?source",
                view.pattern(
                    &format!(
                        "{project} {} ?target . ?target {} ?source ; {} \
                         ?destination",
                        term("target"),
                        term("ontologySource"),
                        term("destination")
                    ),
                    0
                )
            ))
            .await?;
        let mut found = BTreeMap::new(); // bounded: four specification targets.
        while let Some(row) = rows.next().await? {
            let (Term::Literal(source), Term::Literal(destination)) =
                (&row["source"], &row["destination"])
            else {
                bail!("ontologySource and destination must be literals")
            };
            ensure!(
                found
                    .insert(
                        source.value().trim_start_matches("./").to_owned(),
                        destination.value().trim_matches('/').to_owned(),
                    )
                    .is_none(),
                "two specification targets document {}",
                source.value()
            );
        }
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?source WHERE {{ {} }} ORDER BY ?source",
                view.pattern(
                    &format!(
                        "{project} {} ?use . ?use {} {} ; {} ?source",
                        term("collector"),
                        term("collectorType"),
                        term("RdfFileCollector"),
                        term("source")
                    ),
                    0
                )
            ))
            .await?;
        // bounded: one per configured collector use.
        let mut collected = BTreeSet::new();
        while let Some(row) = rows.next().await? {
            if let Term::Literal(source) = &row["source"] {
                collected
                    .insert(source.value().trim_start_matches("./").to_owned());
            }
        }
        Ok(Self {
            routes: found,
            collected,
            declared: BTreeSet::new(),
        })
    }

    /// These specifications, with the files whose specification
    /// publication definitions declare.
    pub(super) fn declaring(mut self, declared: &[String]) -> Self {
        self.declared.extend(declared.iter().cloned());
        self
    }

    /// Whether publication definitions declare the specification of
    /// `relative`.
    pub(super) fn declares(&self, relative: &str) -> bool {
        self.declared.contains(relative)
    }

    /// The route of the configured specification of `relative`, if any.
    pub(super) fn route(&self, relative: &str) -> Option<&str> {
        self.routes.get(relative).map(String::as_str)
    }

    /// Whether the configuration's own specification or documentors
    /// document the subjects of `relative`, so its Data page lists only
    /// the file.
    pub(super) fn documented_elsewhere(&self, relative: &str) -> bool {
        self.routes.contains_key(relative) || self.collected.contains(relative)
    }

    /// Whether a configured specification documents `relative`'s terms,
    /// directly or as a member of the ontology it belongs to.
    pub(super) fn documents(
        &self,
        relative: &str,
        membership: &super::ontology_membership::OntologyMembership,
    ) -> bool {
        self.documented_elsewhere(relative) ||
            membership.parent(relative).is_some_and(|parent| {
                self.documented_elsewhere(&parent.relative)
            })
    }
}
