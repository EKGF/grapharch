//! `grapharch query`: ask the documentation graph of a build a question.
use {
    super::build_graph::BuildGraph,
    anyhow::{Context, Result},
    clap::Args,
    std::path::PathBuf,
};

/// More than any query a person writes.
const QUERY_BYTES: usize = 64 * 1024;

/// One SPARQL query over one documentation graph.
#[derive(Args)]
pub struct QueryRequest {
    /// File with a SPARQL SELECT query.
    #[arg(value_name = "QUERY")]
    pub query: PathBuf,
    #[command(flatten)]
    pub graph: BuildGraph,
}

impl QueryRequest {
    /// Print one line for each solution, as `variable=value` separated by
    /// tabs.
    pub async fn run(&self) -> Result<()> {
        let query =
            async_fs_io::read_bounded(&self.query, QUERY_BYTES)
                .await
                .with_context(|| format!("read {}", self.query.display()))?;
        let query = String::from_utf8(query)?;
        let dataset = self.graph.open().await?;
        let mut rows = dataset.select(query).await?;
        while let Some(row) = rows.next().await? {
            for (variable, value) in row.iter() {
                print!("{variable}={value}\t");
            }
            println!();
        }
        Ok(())
    }
}
