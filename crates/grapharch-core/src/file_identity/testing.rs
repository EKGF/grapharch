//! Graph writers for tests that collect files. A build has the repository of
//! its sources to identify them by; a test has a file anywhere.
use {
    super::{FileIdentifier, FileScope, IdentifiedFile},
    crate::{dataset::Dataset, writer::GraphWriter},
    anyhow::{Context, Result},
    async_trait::async_trait,
    std::{path::Path, sync::Arc},
    tokio::task::JoinHandle,
};

/// The files of one machine, by their place on it.
struct Machine;

#[async_trait]
impl FileIdentifier for Machine {
    async fn identify(&self, path: &Path) -> Result<IdentifiedFile> {
        let path = async_fs_io::canonicalize(path).await?;
        let path = path
            .to_str()
            .context("a file path must be UTF-8")?
            .replace('\\', "/");
        let path = path.trim_start_matches('/');
        Ok(IdentifiedFile {
            iri:  FileScope::Directory("machine".into()).file(path),
            path: path.into(),
        })
    }
}

/// As [`GraphWriter::spawn`], for a test that collects files.
pub fn graph_writer(
    dataset: Dataset,
    capacity: usize,
    byte_limit: usize,
) -> Result<(GraphWriter, JoinHandle<Result<()>>)> {
    let (writer, worker) = GraphWriter::spawn(dataset, capacity, byte_limit)?;
    Ok((writer.identifying(Arc::new(Machine)), worker))
}
