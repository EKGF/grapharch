use {
    crate::{
        rdf_const::{
            classes::OXI_CLASS_FILE_REGISTRY_FILE,
            data_types::{OXI_RDF_XSD_DATETIME, OXI_RDF_XSD_INTEGER},
            predicates::{
                OXI_FILE_REGISTRY_CREATED_AT,
                OXI_FILE_REGISTRY_FILE_SIZE,
                OXI_FILE_REGISTRY_IS_CONTENT_FOR_FILE,
                OXI_FILE_REGISTRY_LAST_MODIFIED,
                OXI_RDFS_LABEL,
            },
        },
        store::LoaderStore,
    },
    oxrdf::{GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::PathBuf,
    tokio::time::Instant,
};

/// The `FileReqistryWriter` registers a file in the given
/// `LoaderStore` and returns the chosen identifier for the file.
///
/// The identifier is chosen based on a SHA-256 hash of the file
/// content, ensuring a unique and reliable identifier for
/// each file. Each changed file results in a new node in the
/// store. For each unique file content, the full file path
/// (relative to the given root directory) is also registered
/// as a node and linked to the file content node.
///
/// This allows retrieval of the file content by its identifier
/// and the full file path by its identifier.
///
/// Additionally, all 'stats' of the given file are registered as
/// triples (of the file content node) in the store, enabling
/// retrieval by their file content node identifier.
pub(crate) struct FileRegistryWriter<'a> {
    store:      &'a LoaderStore,
    graph_name: &'a GraphName,
    file_name:  &'a PathBuf,
    start_time: Instant,
}

impl<'a> FileRegistryWriter<'a> {
    pub fn new(
        store: &'a LoaderStore,
        graph_name: &'a GraphName,
        file_name: &'a PathBuf,
    ) -> Self {
        Self {
            store,
            graph_name,
            file_name,
            start_time: Instant::now(),
        }
    }

    async fn insert_node_of_type(
        &self,
        node: NamedNode,
        node_type: NamedNode,
    ) -> anyhow::Result<()> {
        self.store
            .insert_node_of_type(node, node_type, self.graph_name.clone())
            .await
    }

    pub async fn insert_quad2(
        &self,
        subject: impl Into<NamedOrBlankNode>,
        predicate: impl Into<NamedNode>,
        object: impl Into<Term>,
    ) -> anyhow::Result<()> {
        self.store
            .insert_quad(&Quad::new(
                subject,
                predicate,
                object,
                self.graph_name.clone(),
            ))
            .await
    }

    pub async fn register(&self) -> anyhow::Result<(String, NamedNode)> {
        let file_name_node = NamedNode::new(
            url::Url::from_file_path(self.file_name)
                .map_err(|_| {
                    anyhow::anyhow!(
                        "file registry requires an absolute file path"
                    )
                })?
                .to_string(),
        )?;
        let file = async_fs_io::AsyncFile::open(self.file_name).await?;
        let (file_content_str, file_hash, metadata) = file
            .with_blocking_io(|file| {
                let content = file.read_string_bounded(
                    crate::publication::limits::ARTIFACT_BYTES as usize,
                )?;
                let metadata = file.metadata()?;
                let hash = hex::encode(Sha256::digest(content.as_bytes()));
                Ok::<_, anyhow::Error>((content, hash, metadata))
            })
            .await?;
        let file_content_node =
            NamedNode::new(format!("urn:sha256:{file_hash}"))?;

        self.insert_node_of_type(
            file_name_node.clone(),
            OXI_CLASS_FILE_REGISTRY_FILE.clone(),
        )
        .await?;
        self.insert_quad2(
            file_content_node.clone(),
            OXI_FILE_REGISTRY_IS_CONTENT_FOR_FILE.clone(),
            file_name_node.clone(),
        )
        .await?;

        self.insert_quad2(
            file_name_node.clone(),
            OXI_RDFS_LABEL.clone(),
            Literal::new_simple_literal(&*self.file_name.to_string_lossy()),
        )
        .await?;

        // Register file stats as triples
        let file_stats = vec![
            (
                OXI_FILE_REGISTRY_FILE_SIZE.clone(),
                Literal::new_typed_literal(
                    metadata.len().to_string(),
                    OXI_RDF_XSD_INTEGER.clone(),
                ),
            ),
            (
                OXI_FILE_REGISTRY_LAST_MODIFIED.clone(),
                Literal::new_typed_literal(
                    format!("{:?}", metadata.modified()?),
                    OXI_RDF_XSD_DATETIME.clone(),
                ),
            ),
            (
                OXI_FILE_REGISTRY_CREATED_AT.clone(),
                Literal::new_typed_literal(
                    format!("{:?}", metadata.created()?),
                    OXI_RDF_XSD_DATETIME.clone(),
                ),
            ),
        ];

        for (predicate, object) in file_stats {
            self.insert_quad2(
                file_content_node.clone(),
                predicate.clone(),
                object,
            )
            .await?;
        }

        // Log the time taken for file reading and stats collection
        let elapsed_time = self.start_time.elapsed();
        println!(
            "Time taken to read file and collect stats: {:.2?}",
            elapsed_time
        );

        Ok((file_content_str, file_content_node))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn file_paths_with_spaces_have_valid_rdf_identifiers()
    -> anyhow::Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = root.path().join("document with spaces.md");
        async_fs_io::write_bytes(&path, b"A document.").await?;
        let store = LoaderStore::new_in_memory()?;
        let graph = GraphName::DefaultGraph;
        let result = FileRegistryWriter::new(&store, &graph, &path)
            .register()
            .await;
        root.remove().await?;
        let (text, _) = result?;
        assert_eq!(text, "A document.");
        let statement = store
            .store()
            .quads_for_pattern(
                None,
                Some(OXI_FILE_REGISTRY_IS_CONTENT_FOR_FILE.as_ref()),
                None,
                None,
            )
            .next()
            .expect("file identity statement")?;
        assert_eq!(
            statement.object,
            Term::NamedNode(NamedNode::new(
                url::Url::from_file_path(&path).unwrap().to_string()
            )?)
        );
        Ok(())
    }

    #[tokio::test]
    async fn file_registry_rejects_content_beyond_the_artifact_budget()
    -> anyhow::Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = root.path().join("oversized.txt");
        let file = async_fs_io::AsyncFile::create(&path).await?;
        file.set_len(crate::publication::limits::ARTIFACT_BYTES + 1)
            .await?;
        drop(file);
        let store = LoaderStore::new_in_memory()?;
        let graph = GraphName::DefaultGraph;
        let result = FileRegistryWriter::new(&store, &graph, &path)
            .register()
            .await;
        root.remove().await?;
        let error = match result {
            Err(error) => error,
            Ok(_) => panic!("oversized content was registered"),
        };
        assert!(
            matches!(
                error.downcast_ref::<async_fs_io::FsError>(),
                Some(async_fs_io::FsError::InvalidRequest(_))
            ),
            "content was processed without enforcing its byte budget: \
             {error:#}"
        );
        Ok(())
    }
}
