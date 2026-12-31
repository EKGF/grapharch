//! An RDF file of another Git repository that a project depends on.
use {
    anyhow::{Context, Result},
    async_trait::async_trait,
    grapharch_collectors_git::git,
    grapharch_collectors_rdf::unavailable::Unavailable,
    grapharch_core::{
        Collector,
        Described,
        MissingSource,
        SourceIdentity,
        diagnostic_graph::Observer,
        network::NetworkError,
        writer::ContributionStream,
    },
    oxrdf::NamedNode,
    std::path::{Path, PathBuf},
};

pub(super) struct GitRdfDependency {
    pub(super) project:   String,
    pub(super) processor: NamedNode,
    pub(super) source:    String,
    pub(super) path:      PathBuf,
    pub(super) reference: String,
    /// The file of the definitions that names the repository.
    pub(super) named_in:  Option<String>,
}

impl GitRdfDependency {
    fn missing(&self) -> MissingSource {
        MissingSource {
            source:    format!(
                "{} at {} of {}",
                self.path.display(),
                self.reference,
                self.source
            ),
            reference: self.processor.clone(),
            file:      self.named_in.clone(),
        }
    }
}

#[async_trait]
impl Collector for GitRdfDependency {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: self.processor.as_str(),
            source:    &self.source,
            describes: Described::Address,
        })
    }

    fn states_rdf(&self) -> bool { true }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let scanned = git::remote_repository(
            output.network(),
            &self.source,
            &self.reference,
            Path::new("output/cache/git"),
            &self.project,
        )
        .await;
        let repository = match scanned {
            Ok(repository) => repository,
            Err(error) => {
                let Some(NetworkError::Offline(url)) = NetworkError::of(&error)
                else {
                    return Err(error.context(self.missing()));
                };
                let observer = Observer {
                    project:   &self.project,
                    processor: self.processor.as_str(),
                    source:    &self.source,
                };
                Unavailable::report(&observer, url, &error, output).await?;
                return Ok("git-rdf-unavailable".into());
            },
        };
        repository.provenance.produce(output).await?;
        repository
            .blob(&self.path)
            .await
            .with_context(|| self.missing())?
            .rdf_data_collector(self.processor.as_str())?
            .produce(output)
            .await
    }
}
