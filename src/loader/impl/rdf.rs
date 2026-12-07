use {
    super::super::Loader,
    crate::{
        documentor::{DocumentorImplementor, DocumentorVariant},
        model::Model,
        source::{FileSource, FileSourceImplementor},
        store::LoaderStore,
        util::{FileType, FileTypeSliceStatic, relative_path},
    },
    async_trait::async_trait,
    // futures::future::try_join_all,
    // oxigraph::store::BulkLoader,
    oxrdf::NamedNodeRef,
    oxrdfio::{RdfFormat, RdfParser},
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
    tracing::info,
};

/// This loader is used to load RDF files into the loader store.
/// It can load all known RDF file types.
#[derive(Debug)]
pub struct RDFLoader {}

#[async_trait]
impl Loader for RDFLoader {
    fn file_types(&self) -> FileTypeSliceStatic {
        &[
            &FileType::Turtle,
            &FileType::JSONLD,
            &FileType::RdfXml,
            &FileType::NTriples,
            &FileType::N3,
            &FileType::NQuads,
            &FileType::TriG,
        ]
    }

    /// Use the bulk loader of OxiGraph to load all the given RDF
    /// files into the given loader store.
    async fn load_files(
        &self,
        file_source: &FileSourceImplementor,
        file_names: &[&PathBuf],
        loader_store: LoaderStore,
        doc_model: Arc<Model>,
    ) -> anyhow::Result<Vec<DocumentorImplementor>> {
        let documentors =
            futures::future::try_join_all(file_names.iter().map(|file_name| {
                self.load_file(
                    file_source,
                    file_name.as_path(),
                    loader_store.clone(),
                    doc_model.clone(),
                )
            }))
            .await?
            .into_iter()
            .flatten()
            .collect();

        Ok(documentors)
    }
}

impl std::fmt::Display for RDFLoader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RDF-loader")
    }
}

impl RDFLoader {
    async fn load_file(
        &self,
        file_source: &FileSourceImplementor,
        file_name: &Path,
        loader_store: LoaderStore,
        doc_model: Arc<Model>,
    ) -> anyhow::Result<Vec<DocumentorImplementor>> {
        info!(
            "Loading RDF file {:}",
            relative_path(file_name, file_source.root_path().unwrap())
                .display()
        );
        let file_name_clone = file_name.to_path_buf().clone();
        let parser = self.get_parser(file_name_clone.as_path())?;
        let file_source_clone = file_source.clone();

        let reader = async_fs_io::AsyncFile::open(&file_name_clone).await?;
        let documentors_result = reader
            .with_blocking_io(move |reader| {
                let store = loader_store.store();
                let file_name_x = file_name_clone.as_path();
                load_bulk_rdf(&store, parser, reader)?;
                info!(
                    "Successfully loaded RDF data from {}",
                    file_name_x.display()
                );

                // Check if this is an OWL ontology
                let query = r#"
                PREFIX owl: <http://www.w3.org/2002/07/owl#>
                PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
                ASK WHERE {
                    GRAPH ?g {
                        ?s rdf:type owl:Ontology .
                    }
                }
            "#;

                let is_ontology = match oxigraph::sparql::SparqlEvaluator::new()
                    .parse_query(query)?
                    .on_store(&store)
                    .execute()?
                {
                    oxigraph::sparql::QueryResults::Boolean(b) => b,
                    _ => false,
                };
                info!("Is OWL ontology: {}", is_ontology);

                let mut documentors: Vec<DocumentorImplementor> = vec![];
                let documentor = DocumentorImplementor::new(
                    DocumentorVariant::OWLOntology,
                    Some(file_source_clone),
                    Some(file_name_clone.as_path()),
                    loader_store,
                    doc_model,
                );
                documentors.push(documentor);

                Ok::<Vec<DocumentorImplementor>, anyhow::Error>(documentors)
            })
            .await?;

        Ok(documentors_result)
    }

    #[allow(unused)]
    fn get_parser(&self, file_name: &Path) -> anyhow::Result<RdfParser> {
        let graph_name = NamedNodeRef::new("http://example.com/g2")?;
        let base_iri = "http://example.com";

        let extension = file_name.extension().unwrap().to_str().unwrap();

        if let Some(format) = RdfFormat::from_extension(extension) {
            Ok(RdfParser::from_format(format)
                .with_base_iri(base_iri)?
                .without_named_graphs()
                .with_default_graph(graph_name))
        } else {
            Err(anyhow::anyhow!(
                "Unsupported file type: {}",
                extension
            ))
        }
    }
}

fn load_bulk_rdf(
    store: &oxigraph::store::Store,
    parser: RdfParser,
    reader: impl std::io::Read,
) -> anyhow::Result<()> {
    let mut loader = store.bulk_loader();
    loader.load_from_reader(parser, reader)?;
    loader.commit()?;
    Ok(())
}

#[cfg(test)]
mod bulk_commit_tests {
    use super::*;
    #[test]
    fn final_bulk_batch_is_visible_before_documentor_queries()
    -> anyhow::Result<()> {
        let store = oxigraph::store::Store::new()?;
        load_bulk_rdf(
            &store,
            RdfParser::from_format(RdfFormat::Turtle),
            b"<urn:subject> <urn:predicate> <urn:object> .".as_slice(),
        )?;
        assert_eq!(
            store.len()?,
            1,
            "loading must acknowledge the final pending batch"
        );
        assert!(
            load_bulk_rdf(
                &store,
                RdfParser::from_format(RdfFormat::Turtle),
                b"invalid Turtle".as_slice()
            )
            .is_err()
        );
        Ok(())
    }
}
