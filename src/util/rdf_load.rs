use {
    console::style,
    futures::TryStreamExt,
    oxigraph::store::Store,
    oxrdf::{GraphName, GraphNameRef},
    oxrdfio::{RdfFormat, RdfParser},
    reqwest::Client,
    std::sync::Arc,
    tokio::task,
    tracing::info,
    url::Url,
};

/// Loads an ontology from a file into a store.
pub async fn rdf_load(
    store: Arc<Store>,
    file_path: &String,
    base_iri: String,
    graph: GraphNameRef<'_>,
) -> anyhow::Result<()> {
    if let Ok(url) = Url::parse(file_path) {
        rdf_load_from_url(store, url, base_iri, graph).await?;
    } else {
        rdf_load_from_file(store, file_path, base_iri, graph).await?;
    }

    Ok(())
}

/// Loads an ontology from a URL into a store.
async fn rdf_load_from_url(
    store: Arc<Store>,
    url: Url,
    base_iri: String,
    graph: GraphNameRef<'_>,
) -> anyhow::Result<()> {
    info!(
        "{} {}...",
        style("Loading ontology from URL").green().bold(),
        style(url.clone()).blue().bold()
    );

    let client = Client::new();
    let response =
        client.get(url).send().await.map_err(|e| {
            anyhow::Error::new(e).context("Failed to send request")
        })?;
    if !response.status().is_success() {
        return Err(anyhow::Error::msg(format!(
            "Failed to fetch URL: {}",
            response.status()
        )));
    }
    let mut stream = response.bytes_stream().map_err(std::io::Error::other);
    let mut buffer = Vec::new();
    while let Some(chunk) = stream.try_next().await? {
        buffer.extend_from_slice(&chunk);
    }

    let base_iri = base_iri.clone();
    let graph = GraphName::from(graph);
    task::spawn_blocking(move || -> anyhow::Result<()> {
        let reader = std::io::Cursor::new(buffer);

        // for quad in RdfParser::from_format(RdfFormat::Turtle)
        //     .rename_blank_nodes()
        //     .for_reader(reader)
        // {
        //     match quad {
        //         Ok(quad) => info!("{:?}", quad),
        //         Err(e) => return Err(anyhow::Error::msg(e)),
        //     }
        // }

        store
            .load_from_reader(
                RdfParser::from_format(RdfFormat::Turtle)
                    .with_base_iri(base_iri)
                    .map_err(anyhow::Error::msg)?
                    .without_named_graphs() // No named graph allowed in the input
                    .with_default_graph(graph),
                reader,
            )
            .map_err(anyhow::Error::msg)?;
        Ok(())
    })
    .await??;

    info!(
        "{}",
        style("Ontology loaded successfully.").green().bold()
    );

    Ok(())
}

/// Loads an ontology from a file into a store.
async fn rdf_load_from_file(
    store: Arc<Store>,
    file_path: &String,
    base_iri: String,
    graph: GraphNameRef<'_>,
) -> anyhow::Result<()> {
    info!(
        "{} {}...",
        style("Loading ontology from file").green().bold(),
        file_path
    );

    let file = async_fs_io::AsyncFile::open(file_path).await?;

    let base_iri = base_iri.clone();
    let graph = GraphName::from(graph);
    file.with_blocking_io(move |reader| -> anyhow::Result<()> {
        store
            .load_from_reader(
                RdfParser::from_format(RdfFormat::Turtle)
                    .with_base_iri(base_iri)
                    .map_err(anyhow::Error::msg)?
                    .without_named_graphs()
                    .with_default_graph(graph),
                reader,
            )
            .map_err(anyhow::Error::msg)?;
        Ok(())
    })
    .await?;

    info!(
        "{}",
        style("Ontology loaded successfully.").green().bold()
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn missing_rdf_files_preserve_the_filesystem_error()
    -> anyhow::Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = root.path().join("missing.ttl").to_str().unwrap().to_owned();
        let store = Arc::new(Store::new()?);
        let result = rdf_load_from_file(
            store,
            &path,
            "https://example.org/".into(),
            GraphNameRef::DefaultGraph,
        )
        .await;
        root.remove().await?;
        let error = result.expect_err("missing RDF file was accepted");
        assert_eq!(
            error
                .downcast_ref::<async_fs_io::FsError>()
                .and_then(async_fs_io::FsError::kind),
            Some(std::io::ErrorKind::NotFound),
            "filesystem error kind was lost: {error:#}"
        );
        Ok(())
    }
    #[tokio::test]
    async fn rdf_files_stream_into_the_requested_graph() -> anyhow::Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = root.path().join("ontology.ttl");
        async_fs_io::write_bytes(&path, b"<item> <urn:predicate> \"value\" .")
            .await?;
        let store = Arc::new(Store::new()?);
        let graph = oxrdf::NamedNode::new("urn:requested-graph")?;
        rdf_load_from_file(
            store.clone(),
            &path.to_str().unwrap().to_owned(),
            "https://example.org/".into(),
            GraphNameRef::NamedNode(graph.as_ref()),
        )
        .await?;
        root.remove().await?;
        assert_eq!(store.len()?, 1);
        let quad = store.iter().next().expect("parsed RDF statement")?;
        assert_eq!(quad.graph_name, GraphName::NamedNode(graph));
        assert_eq!(
            quad.subject.to_string(),
            "<https://example.org/item>"
        );
        Ok(())
    }
}
