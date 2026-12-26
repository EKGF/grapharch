//! An RDF file of another Git repository that a project depends on.
use {
    anyhow::Result,
    async_trait::async_trait,
    grapharch_collectors_git::git,
    grapharch_collectors_rdf::unavailable::Unavailable,
    grapharch_core::{
        Collector,
        SourceIdentity,
        SourceRole,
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
}

#[async_trait]
impl Collector for GitRdfDependency {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: self.processor.as_str(),
            source:    &self.source,
        })
    }

    fn role(&self) -> SourceRole { SourceRole::Definition }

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
                    return Err(error);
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
            .await?
            .rdf_collector(self.processor.as_str(), false)?
            .produce(output)
            .await
    }
}
