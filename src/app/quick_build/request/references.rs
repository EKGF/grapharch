//! Stream retained reference decisions into the exported documentation graph.
use {
    anyhow::Result,
    async_fs_io::{AsyncFile, OpenOptions},
    std::path::Path,
    tokio::io::AsyncWriteExt,
};

pub(in crate::app::quick_build) async fn append(
    graph: &Path,
    references: &Path,
) -> Result<()> {
    let Some(mut source) = AsyncFile::open_if_exists(references).await? else {
        return Ok(());
    };
    let mut destination = OpenOptions::new().append(true).open(graph).await?;
    // Tokio copies through a fixed-size buffer, independent of graph size.
    tokio::io::copy(&mut source, &mut destination).await?;
    AsyncWriteExt::flush(&mut destination).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn streamed_references_preserve_the_exported_graph() -> Result<()> {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let graph = directory.path().join("documentation.nq");
        let references = directory.path().join("references.nq");
        async_fs_io::write_bytes(&graph, b"existing graph\n").await?;
        // bounded: fixed 11,000-record fixture, larger than the streaming
        // buffer.
        let records = b"<urn:s> <urn:p> <urn:o> .\n".repeat(11_000);
        async_fs_io::write_bytes(&references, &records).await?;
        append(&graph, &references).await?;
        let bytes =
            async_fs_io::read_bounded(&graph, records.len() + 15).await?;
        assert_eq!(&bytes[..15], b"existing graph\n");
        assert_eq!(&bytes[15..], records);
        directory.remove().await?;
        Ok(())
    }

    #[tokio::test]
    async fn absent_references_are_optional_but_missing_graph_is_an_error()
    -> Result<()> {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let graph = directory.path().join("documentation.nq");
        let references = directory.path().join("references.nq");
        append(&graph, &references).await?;
        assert!(!async_fs_io::try_exists(&graph).await?);
        async_fs_io::write_bytes(&references, b"<urn:s> <urn:p> <urn:o> .\n")
            .await?;
        let error = append(&graph, &references).await.unwrap_err();
        assert_eq!(
            error.downcast_ref::<async_fs_io::FsError>().unwrap().kind(),
            Some(std::io::ErrorKind::NotFound)
        );
        directory.remove().await?;
        Ok(())
    }
}
