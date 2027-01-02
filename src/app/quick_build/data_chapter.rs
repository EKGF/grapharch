//! The Data chapter of a website: the data, schema and RDF files of its
//! source tree, each with one home, and the ontologies among them with their
//! Overview and specification. A zero-configuration build and a configured
//! website build share it, so both have the same Data → Datasets and Data →
//! Ontologies pages.
use {
    super::{
        definitions::OwnDefinitions,
        discover::Inventory,
        graph_source::GraphSource,
        ontology_home::OntologyHome,
        ontology_membership::PageNote,
        unusable_resources::CollectedData,
        use_case_files::UseCaseFiles,
    },
    crate::{
        app::own_ontology::{OntologySource, OwnOntology},
        registry::collectors::discovered::{PythonCode, Reader},
    },
    anyhow::{Result, bail},
    grapharch_class_diagram::ClassDiagrams,
    grapharch_collectors_data::{
        data_file::DataFile,
        data_schema::SchemaFile,
        python::PythonFile,
    },
    grapharch_core::{
        Collector,
        dataset::{Dataset, identity},
        namespace::term,
        site_issue::SiteIssue,
        source_file::SourceRoot,
        source_walk::SourceWalk,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentor_support::prefix_limit::PrefixLimit,
    grapharch_documentors_rdf::RdfPageLimits,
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
    use_cases: UseCaseFiles,
}

/// The ontologies of the Data chapter, between their pages and their
/// specifications.
pub(crate) struct Ontologies {
    pub(super) homes: Vec<OntologyHome>,
    /// What each file page says of the ontologies it belongs to.
    pub(super) notes: Vec<PageNote>,
}

impl DataSources {
    /// The data, RDF and use case files among a configured website's
    /// `discovered` sources beneath `root`, without its configuration file
    /// `skip`. A file the configuration already collects belongs to its own
    /// documentors, never to a use case found here. `every` finds every file
    /// beneath `root`, of any kind, for the directory trees of use cases.
    pub(crate) async fn configured(
        root: &Path,
        discovered: Vec<PathBuf>,
        every: SourceWalk,
        skip: Option<&Path>,
        configured: &ConfiguredSpecifications,
        ontology: Option<Arc<OwnOntology>>,
        python: PythonCode,
    ) -> Result<Self> {
        let mut files = Vec::new(); // bounded: the discovery source budget.
        let mut collected = Vec::new(); // bounded: the discovery source budget.
        for path in discovered {
            if Some(path.as_path()) == skip {
                continue;
            }
            let relative = grapharch_core::page::source_path(root, &path)?;
            if configured.collected.contains(&relative) {
                collected.push(path);
            } else {
                files.push(path);
            }
        }
        let (use_cases, mut inventory) = UseCaseFiles::split(
            &Inventory::configured(
                root.to_owned(),
                SourceRoot::enclosing(root).await?,
                skip.map(Path::to_owned),
                files,
                python,
            ),
            every,
        )
        .await?;
        inventory.files.extend(collected);
        if let Some(ontology) = ontology {
            inventory.files.extend(ontology.paths().cloned());
            inventory.ontology = Some(ontology);
        }
        let mut files = Vec::new(); // bounded: the inventory.
        for path in &inventory.files {
            if inventory.readers(path)?.into_iter().any(Reader::is_data) {
                files.push((inventory.relative(path)?, path.clone()));
            }
        }
        files.sort();
        inventory.files = files.into_iter().map(|(_, path)| path).collect();
        Ok(Self { inventory, use_cases })
    }

    /// No file, for a publication that only its configured collectors, defined
    /// in `definitions`, give data.
    pub(crate) async fn none(root: &Path, definitions: &Path) -> Result<Self> {
        Ok(Self {
            inventory: Inventory::configured(
                root.to_owned(),
                SourceRoot::enclosing(root).await?,
                Some(definitions.to_owned()),
                Vec::new(),
                PythonCode::Omitted,
            ),
            use_cases: UseCaseFiles::default(),
        })
    }

    /// Without the files of the Data chapter, for a website that has none:
    /// the use case files and the code.
    pub(crate) fn without_data(mut self) -> Result<Self> {
        let mut code = Vec::new(); // bounded: the inventory.
        for path in &self.inventory.files {
            if self.inventory.readers(path)?.contains(&Reader::Python) {
                code.push(path.clone());
            }
        }
        self.inventory.files = code;
        Ok(self)
    }

    /// Whether `path` is collected here rather than as a page or download.
    pub(crate) fn contains(&self, path: &Path) -> bool {
        self.use_cases.contains(path) ||
            self.inventory.files.iter().any(|file| file == path)
    }

    /// The collectors of every file: its distribution, the schema or code it
    /// holds, and its statements. A file a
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
        let own = OwnDefinitions::read(view, &self.inventory).await?;
        // bounded: the discovery source budget, a few collectors per file.
        let mut work =
            self.use_cases.collectors(&self.inventory, project).await?;
        for path in &self.inventory.files {
            let readers = self.inventory.readers(path)?;
            let root = self.inventory.root_of(path);
            let file = self.inventory.file(path);
            if readers.contains(&Reader::Data) &&
                let Some(data) = DataFile::new(project, root, file.clone())?
            {
                work.push(Arc::new(data));
            }
            if readers.contains(&Reader::Schema) &&
                let Some(schema) =
                    SchemaFile::new(project, root, file.clone())?
            {
                work.push(Arc::new(schema));
            }
            let relative = self.inventory.relative(path)?;
            let collector =
                identity("quick-source", &[project.as_str(), &relative]);
            if readers.contains(&Reader::Python) {
                work.push(Arc::new(
                    PythonFile::new(
                        project,
                        &collector,
                        file.clone(),
                        relative.clone(),
                    )?
                    .leaving_models(self.inventory.python.leaves_models()),
                ));
            }
            if !readers.contains(&Reader::Graph) ||
                configured.collected.contains(&relative)
            {
                continue;
            }
            let defines = own.contains(file.name());
            let source =
                GraphSource::new(project.as_str(), collector.as_str(), file)
                    .await?
                    .retaining_text();
            // The project's own definitions must be right; data need not be.
            work.push(Arc::new(
                if defines { source } else { source.content() },
            ));
        }
        Ok(work)
    }

    /// What was collected from these files and by the collectors that the
    /// project configures.
    pub(crate) async fn collected<'a>(
        &'a self,
        dataset: &'a Dataset,
        project: &'a NamedNode,
    ) -> Result<CollectedData<'a>> {
        let processors = self.use_cases.processors(&self.inventory, project)?;
        CollectedData::new(dataset, project, &self.inventory, processors).await
    }

    /// Write each RDF file's page at its home; the ontologies are returned
    /// for their specifications, and the pages' limits to settle when the
    /// rest of the website is written. `max_prefixes`, from the command line,
    /// outranks the project's `ga:maxSourcePrefixes`.
    pub(crate) async fn document(
        &self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        max_prefixes: Option<PrefixLimit>,
    ) -> Result<(Ontologies, RdfPageLimits)> {
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_collected_for(project.as_str()).await?,
        );
        let declared = PrefixLimit::read(&view, project).await?;
        let pages = super::rdf_pages::rdf_pages(
            dataset,
            writer,
            project,
            &self.inventory,
            ClassDiagrams::local(),
            &ConfiguredSpecifications::read(dataset, project).await?,
            grapharch_documentors_rdf::ReferenceLimits {
                prefixes: max_prefixes.or(declared).unwrap_or_default(),
                ..Default::default()
            },
        )
        .await?;
        Ok((
            Ontologies { homes: pages.ontologies, notes: pages.notes },
            pages.limits,
        ))
    }
}

impl Ontologies {
    /// Whether the Data chapter has no ontology and no file note.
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
                        .map(|member| member.file.path().to_owned())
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
    /// Specs chapter lists that one instead of the generated edition.
    declared:  BTreeSet<String>,
    /// Second specification targets of one file, skipped.
    issues:    Vec<SiteIssue>,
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
                "SELECT ?source ?destination WHERE {{ {} }} ORDER BY ?source \
                 ?destination",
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
        let mut issues = Vec::new(); // bounded: four specification targets.
        while let Some(row) = rows.next().await? {
            let Term::Literal(destination) = &row["destination"] else {
                bail!("destination must be a literal")
            };
            let source = OntologySource::parse(&row["source"])?.relative();
            let destination = destination.value().trim_matches('/').to_owned();
            match found.get(&source) {
                // The first target documents the file; a second one is
                // skipped.
                Some(kept) if kept != &destination => {
                    issues.push(SiteIssue::DuplicateSpecificationTarget {
                        source,
                        kept: format!("{kept}/"),
                        dropped: format!("{destination}/"),
                    });
                },
                Some(_) => {},
                None => {
                    found.insert(source, destination);
                },
            }
        }
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?source WHERE {{ {} FILTER(?kind IN ({}, \
                 {})) }} ORDER BY ?source",
                view.pattern(
                    &format!(
                        "{project} {} ?use . ?use {} ?kind ; {} ?source",
                        term("collector"),
                        term("collectorType"),
                        term("source")
                    ),
                    0
                ),
                term("RdfFileCollector"),
                term("OwlFileCollector"),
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
            issues,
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

    /// The specification targets skipped because an earlier one documents
    /// the same file.
    pub(crate) fn issues(&self) -> &[SiteIssue] { &self.issues }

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

#[cfg(test)]
mod tests {
    use {
        super::ConfiguredSpecifications,
        anyhow::Result,
        grapharch_core::{
            dataset::Dataset,
            namespace::term,
            site_issue::SiteIssue,
            writer::GraphWriter,
        },
        oxrdf::{GraphName, Literal, NamedNode, Quad},
    };

    /// Two targets documenting one file keep the first, by destination,
    /// and report the second.
    #[tokio::test]
    async fn a_second_specification_target_is_an_issue() -> Result<()> {
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 1024 * 1024)?;
        let project = NamedNode::new("urn:example:project")?;
        let mut stream = writer
            .begin(
                project.as_str(),
                "urn:example:definitions",
                project.as_str(),
                "1",
            )
            .await?;
        for (target, destination) in
            [("urn:example:b", "spec/b"), ("urn:example:a", "spec/a")]
        {
            let target = NamedNode::new(target)?;
            let facts: [(NamedNode, NamedNode, oxrdf::Term); 3] = [
                (
                    project.clone(),
                    term("target"),
                    target.clone().into(),
                ),
                (
                    target.clone(),
                    term("ontologySource"),
                    Literal::new_simple_literal("./ontology/harbour.ttl")
                        .into(),
                ),
                (
                    target.clone(),
                    term("destination"),
                    Literal::new_simple_literal(destination).into(),
                ),
            ];
            for (subject, predicate, object) in facts {
                stream
                    .write(Quad::new(
                        subject,
                        predicate,
                        object,
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
        }
        stream.complete().await?;
        let specifications =
            ConfiguredSpecifications::read(&dataset, &project).await?;
        drop(writer);
        worker.await??;
        assert_eq!(
            specifications.route("ontology/harbour.ttl"),
            Some("spec/a")
        );
        assert_eq!(specifications.issues(), [
            SiteIssue::DuplicateSpecificationTarget {
                source:  "ontology/harbour.ttl".to_owned(),
                kept:    "spec/a/".to_owned(),
                dropped: "spec/b/".to_owned(),
            }
        ]);
        Ok(())
    }
}
