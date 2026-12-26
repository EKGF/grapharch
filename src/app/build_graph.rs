//! The documentation graph that a build wrote, to inspect it afterwards.
use {
    super::project_directory::ProjectDirectory,
    anyhow::{Context, Result, bail},
    clap::Args,
    grapharch_core::dataset::Dataset,
    std::path::{Path, PathBuf},
};

/// The graph of a build with one publication.
const GRAPH: &str = "documentation.nq";

/// Which documentation graph a command reads.
#[derive(Args)]
pub struct BuildGraph {
    /// Documentation graph of a build (default:
    /// .grapharch/output/documentation.nq in the current directory).
    #[arg(value_name = "GRAPH")]
    pub graph: Option<PathBuf>,
}

impl BuildGraph {
    /// Read the graph into memory, and leave the file as it is.
    pub(crate) async fn open(&self) -> Result<Dataset> {
        let path = match &self.graph {
            Some(path) => path.clone(),
            None => Self::of_directory(Path::new(".")).await?,
        };
        let dataset = Dataset::memory()?;
        dataset.import(path.clone()).await.with_context(|| {
            format!("read the documentation graph {}", path.display())
        })?;
        Ok(dataset)
    }

    /// The graph in the default output of `source`.
    async fn of_directory(source: &Path) -> Result<PathBuf> {
        let source = async_fs_io::canonicalize(source).await?;
        let graph = ProjectDirectory::of(&source).await?.output().join(GRAPH);
        if !async_fs_io::try_exists(&graph).await? {
            bail!(
                "there is no documentation graph {}; run `grapharch build` \
                 first, or name the graph of another build",
                graph.display()
            )
        }
        Ok(graph)
    }
}
