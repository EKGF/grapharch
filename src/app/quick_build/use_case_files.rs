//! The files of a website's use cases, taken out of its ordinary sources:
//! together they are one dataset instead of one page and dataset each. Every
//! file in their directory trees is also kept as it is, byte for byte.
use {
    super::{discover::Inventory, graph_source::GraphSource},
    anyhow::Result,
    grapharch_collectors_asset::{OriginalFile, OriginalRoom},
    grapharch_collectors_use_cases::UseCaseSources,
    grapharch_core::{
        Collector,
        dataset::identity,
        source_walk::{LeftOutSources, SourceWalk},
    },
    oxrdf::NamedNode,
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// The use case files of one inventory.
#[derive(Default)]
pub(super) struct UseCaseFiles {
    sources:  UseCaseSources,
    /// The files of their trees that the search for them had no room for.
    left_out: Option<LeftOutSources>,
}

impl UseCaseFiles {
    /// Split `inventory` into its use case files and everything else. A
    /// query file no use case claims has no page and is dropped. `every`
    /// finds every file of the root of the inventory, of any kind: it is
    /// used only for the directory trees of use cases.
    pub(super) async fn split(
        inventory: &Inventory,
        every: SourceWalk,
    ) -> Result<(Self, Inventory)> {
        let mut sources =
            UseCaseSources::find(&inventory.root, &inventory.files).await?;
        let left_out = sources.keep_every_file(every).await?;
        let files = inventory
            .files
            .iter()
            .filter(|path| {
                !sources.claims(path) &&
                    !grapharch_collectors_use_cases::companion(path)
            })
            .cloned()
            .collect();
        let rest = Inventory {
            root: inventory.root.clone(),
            defined: inventory.defined.clone(),
            names: inventory.names.clone(),
            pinned: inventory.pinned.clone(),
            files,
            mkdocs: inventory.mkdocs.clone(),
            mdbook: inventory.mdbook.clone(),
            python: inventory.python.clone(),
            left_out: inventory.left_out.clone(),
            ontology: inventory.ontology.clone(),
        };
        Ok((Self { sources, left_out }, rest))
    }

    pub(super) fn is_empty(&self) -> bool { self.sources.is_empty() }

    pub(super) fn contains(&self, path: &Path) -> bool {
        self.sources.claims(path)
    }

    /// The processors of the statements in the RDF files of `inventory` and
    /// in these.
    pub(super) fn processors(
        &self,
        inventory: &Inventory,
        project: &NamedNode,
    ) -> Result<BTreeSet<NamedNode>> {
        inventory
            .files
            .iter()
            .map(PathBuf::as_path)
            .filter(|path| super::discover::rdf(path))
            .chain(self.sources.rdf_files())
            .map(|path| {
                Ok(identity("quick-source", &[
                    project.as_str(),
                    &inventory.relative(path)?,
                ]))
            })
            .collect() // bounded: the discovery source budget.
    }

    /// The collectors of the files' distributions and texts, of the RDF
    /// files' statements, each still credited to its own file, and of the
    /// original bytes of every file.
    pub(super) async fn collectors(
        &self,
        inventory: &Inventory,
        project: &NamedNode,
    ) -> Result<Vec<Arc<dyn Collector>>> {
        let mut work = self.sources.collectors(project)?;
        let mut room = OriginalRoom::default();
        for path in self.sources.originals() {
            work.push(Arc::new(
                OriginalFile::new(project, inventory.file(path), &mut room)
                    .await?,
            ));
        }
        if let Some(left_out) = &self.left_out {
            work.push(Arc::new(left_out.clone().report(project)));
        }
        for path in self.sources.rdf_files() {
            let relative = inventory.relative(path)?;
            let collector =
                identity("quick-source", &[project.as_str(), &relative]);
            work.push(Arc::new(
                GraphSource::new(
                    project.as_str(),
                    collector.as_str(),
                    inventory.file(path),
                )
                .await?
                .content(),
            ));
        }
        Ok(work)
    }
}
