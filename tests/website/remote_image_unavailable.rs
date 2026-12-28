//! A remote image whose host fails in another way on a later build into the
//! same dataset: the build goes on and the recorded cause is the latest one.
use {
    anyhow::Result,
    grapharch_collectors_image::HttpImage,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        network::Network,
        remote_image::RemoteImageCache,
        writer::GraphWriter,
    },
    tokio::{io::AsyncWriteExt, net::TcpListener},
};

const PROJECT: &str = "urn:harbour:project";

/// The causes recorded for the image `processor` collects.
async fn causes(dataset: &Dataset, processor: &str) -> Result<Vec<String>> {
    let snapshot = dataset.snapshot_for_processor(PROJECT, processor).await?;
    let pattern = Dataset::logical_pattern(
        &snapshot,
        "?issue <http://www.w3.org/ns/shacl#resultMessage> ?message",
        0,
    );
    let mut rows = dataset
        .select(format!("SELECT ?message WHERE {{ {pattern} }}"))
        .await?;
    let mut messages = Vec::new(); // bounded: one image's issues.
    while let Some(row) = rows.next().await? {
        messages.push(row["message"].to_string());
    }
    Ok(messages)
}

/// Collect one image twice: its host first answers without TLS, then refuses
/// the connection.
async fn host_fails_differently(cache: Option<RemoteImageCache>) -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("https://{}/crane.png", listener.local_addr()?);
    let host = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await?;
        socket
            .write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n")
            .await?;
        anyhow::Ok(())
    });
    let image = HttpImage::new(PROJECT, &url)?;
    let image = match cache {
        Some(cache) => image.with_cache(cache),
        None => image,
    };
    let processor = image.identity()?.processor.to_owned();
    let dataset = Dataset::memory()?.with_network(Network::online());
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
    image.collect(&writer).await?;
    let first = causes(&dataset, &processor).await?;
    host.await??;
    image.collect(&writer).await?;
    let second = causes(&dataset, &processor).await?;
    drop(writer);
    worker.await??;
    assert_eq!(
        (first.len(), second.len()),
        (1, 1),
        "{first:?} {second:?}"
    );
    assert_ne!(first, second, "the latest cause is recorded");
    Ok(())
}

#[tokio::test]
async fn the_latest_cause_replaces_the_recorded_one() -> Result<()> {
    host_fails_differently(None).await
}

#[tokio::test]
async fn the_latest_cause_replaces_the_recorded_one_with_a_cache() -> Result<()>
{
    let directory = tempfile::tempdir()?;
    host_fails_differently(Some(RemoteImageCache::at(directory.path()))).await
}
