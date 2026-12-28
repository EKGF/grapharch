//! The files of a website's use cases, taken out of its ordinary sources:
//! together they are one dataset instead of one page and dataset each.
use {
    super::{discover::Inventory, graph_source::GraphSource},
    anyhow::Result,
    grapharch_collectors_use_cases::UseCaseSources,
    grapharch_core::{Collector, dataset::identity},
    oxrdf::NamedNode,
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// The use case files of one inventory.
#[derive(Default)]
pub(super) struct UseCaseFiles(UseCaseSources);

impl UseCaseFiles {
    /// Split `inventory` into its use case files and everything else. A
    /// query file no use case claims has no page and is dropped.
    pub(super) async fn split(
        inventory: &Inventory,
    ) -> Result<(Self, Inventory)> {
        let sources =
            UseCaseSources::find(&inventory.root, &inventory.files).await?;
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
        Ok((Self(sources), rest))
    }

    pub(super) fn is_empty(&self) -> bool { self.0.is_empty() }

    pub(super) fn contains(&self, path: &Path) -> bool { self.0.claims(path) }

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
            .chain(self.0.rdf_files())
            .map(|path| {
                Ok(identity("quick-source", &[
                    project.as_str(),
                    &inventory.relative(path)?,
                ]))
            })
            .collect() // bounded: the discovery source budget.
    }

    /// The collectors of the files' distributions and texts, and of the RDF
    /// files' statements, each still credited to its own file.
    pub(super) async fn collectors(
        &self,
        inventory: &Inventory,
        project: &NamedNode,
    ) -> Result<Vec<Arc<dyn Collector>>> {
        let mut work = self.0.collectors(project)?;
        for path in self.0.rdf_files() {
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
