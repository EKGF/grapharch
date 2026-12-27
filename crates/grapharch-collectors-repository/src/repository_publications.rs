//! Build-time repository publication discovery, retained as native RDF.
mod api;
#[cfg(test)]
mod tests;
use {
    anyhow::{Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity},
        namespace::term,
        network::Network,
        rfc3339::Rfc3339,
        view::RevisionView,
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};
const DCT: &str = "http://purl.org/dc/terms/";
const DOAP: &str = "http://usefulinc.com/ns/doap#";
const DCAT: &str = "http://www.w3.org/ns/dcat#";

/// Stable diagnostic code of a service that did not list the published
/// branches of a repository.
pub const REPOSITORY_PUBLICATIONS_UNAVAILABLE: &str =
    "repository-publications-unavailable";

pub struct RepositoryPublications {
    project:    String,
    processor:  NamedNode,
    source:     String,
    repository: String,
    subject:    NamedNode,
    path:       String,
    hidden:     Vec<String>,
    reserved:   Vec<String>,
}
impl RepositoryPublications {
    pub async fn configured(
        project: &str,
        processor: &NamedNode,
        source: &str,
        view: &RevisionView,
    ) -> Result<Self> {
        let url = url::Url::parse(source)?;
        ensure!(
            url.scheme() == "https" &&
                url.host_str() == Some("github.com") &&
                url.username().is_empty() &&
                url.password().is_none() &&
                url.query().is_none() &&
                url.fragment().is_none(),
            "repository publications require a GitHub repository HTTPS URL"
        );
        let repository = url.path().trim_matches('/').to_owned();
        let parts: Vec<_> = repository.split('/').collect(); // bounded: validated owner/name pair.
        ensure!(
            parts.len() == 2 &&
                parts.iter().all(|p| {
                    !p.is_empty() &&
                        p.bytes().all(|c| {
                            c.is_ascii_alphanumeric() || b"-_.".contains(&c)
                        })
                }),
            "repository source must identify owner/name"
        );
        let path = view.text(processor, "publicationPath").await?;
        ensure!(
            !path.is_empty() &&
                path.ends_with('/') &&
                path.split('/').filter(|p| !p.is_empty()).all(|p| {
                    p != "." &&
                        p != ".." &&
                        p.bytes().all(|c| {
                            c.is_ascii_alphanumeric() || b"-_.".contains(&c)
                        })
                }) &&
                !path.starts_with('/'),
            "publicationPath must be a relative URL directory"
        );
        let subject = view.node(processor, "subject").await?;
        let mut hidden = Vec::new(); // bounded: 16 configured prefixes.
        let mut rows = view.objects(processor, "unlistedBranchPrefix").await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(prefix) = &row["value"] else {
                anyhow::bail!("unlistedBranchPrefix must be text")
            };
            ensure!(
                hidden.len() < 16 &&
                    !prefix.value().is_empty() &&
                    prefix.value().len() <= 128 &&
                    !prefix.value().chars().any(char::is_control),
                "invalid unlisted branch prefix"
            );
            hidden.push(prefix.value().into());
        }
        let mut reserved = Vec::new(); // bounded: 32 source-owned canonical versions.
        let mut members = view
            .objects_by(
                &subject,
                &NamedNode::new(format!("{DCT}hasPart"))?,
            )
            .await?;
        while let Some(row) = members.next().await? {
            let Term::NamedNode(member) = &row["value"] else {
                anyhow::bail!("canonical version must have an IRI")
            };
            let Some(Term::Literal(branch)) = view
                .optional_by(member, &NamedNode::new(format!("{DOAP}branch"))?)
                .await?
            else {
                anyhow::bail!("canonical version requires doap:branch")
            };
            ensure!(
                reserved.len() < 32,
                "canonical version budget exceeded"
            );
            reserved.push(branch.value().into());
        }
        Ok(Self {
            project: project.into(),
            processor: processor.clone(),
            source: source.into(),
            repository,
            subject,
            path,
            hidden,
            reserved,
        })
    }

    async fn observe(
        &self,
        network: &Network,
    ) -> Result<(
        Vec<grapharch_core::publication_inventory::model::Version>,
        String,
    )> {
        if network.is_offline() {
            network.permit(&url::Url::parse(&self.source)?)?;
        }
        api::Api::environment()?
            .observe(
                network,
                &self.repository,
                &self.path,
                &self.hidden,
                &self.reserved,
            )
            .await
    }

    /// Record when the inventory was observed.
    async fn observed_now(
        &self,
        output: &mut ContributionStream,
    ) -> Result<String> {
        let observed = jiff::Timestamp::now().to_rfc3339();
        output
            .write(Quad::new(
                self.subject.clone(),
                NamedNode::new(format!("{DCT}modified"))?,
                Literal::new_typed_literal(
                    &observed,
                    NamedNode::new(
                        "http://www.w3.org/2001/XMLSchema#dateTime",
                    )?,
                ),
                GraphName::DefaultGraph,
            ))
            .await?;
        Ok(observed)
    }

    /// Report that a service did not list the published branches: only the
    /// versions that the sources declare are published.
    async fn unavailable(
        &self,
        error: &anyhow::Error,
        output: &mut ContributionStream,
    ) -> Result<String> {
        let observed = self.observed_now(output).await?;
        let observer = Observer {
            project:   &self.project,
            processor: self.processor.as_str(),
            source:    &self.source,
        };
        observer
            .contribute(
                output,
                &self.subject,
                Diagnostic::new(
                    Severity::Error,
                    REPOSITORY_PUBLICATIONS_UNAVAILABLE,
                    format!(
                        "the published branches of {} could not be read \
                         ({error:#}); only the versions that the sources \
                         declare are listed",
                        self.source
                    ),
                    self.source.as_str(),
                )
                .suggest("Build again when the service answers"),
            )
            .await?;
        Ok(format!(
            "repository-publications-unavailable-v1:{observed}"
        ))
    }
}

#[async_trait]
impl Collector for RepositoryPublications {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: self.processor.as_str(),
            source:    &self.source,
            describes: Described::Address,
        })
    }

    fn role(&self) -> grapharch_core::SourceRole {
        grapharch_core::SourceRole::Definition
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let (versions, revision) = match self.observe(output.network()).await {
            Ok(observed) => observed,
            Err(error) if api::unanswered(&error) => {
                return self.unavailable(&error, output).await;
            },
            Err(error) => return Err(error),
        };
        let observed = self.observed_now(output).await?;
        for version in versions {
            let id =
                grapharch_core::dataset::identity("repository-publication", &[
                    self.subject.as_str(),
                    &version.branch,
                ]);
            output
                .write(Quad::new(
                    self.subject.clone(),
                    NamedNode::new(format!("{DCT}hasPart"))?,
                    id.clone(),
                    GraphName::DefaultGraph,
                ))
                .await?;
            let fields: [(NamedNode, Term); 6] = [
                (
                    NamedNode::new(grapharch_core::namespace::RDF_TYPE)?,
                    NamedNode::new(format!("{DOAP}Version"))?.into(),
                ),
                (
                    NamedNode::new(format!("{DCT}identifier"))?,
                    Literal::new_simple_literal(version.slug).into(),
                ),
                (
                    NamedNode::new(format!("{DCT}title"))?,
                    Literal::new_simple_literal(version.label).into(),
                ),
                (
                    NamedNode::new(format!("{DOAP}branch"))?,
                    Literal::new_simple_literal(version.branch).into(),
                ),
                (
                    NamedNode::new(format!("{DCAT}accessURL"))?,
                    NamedNode::new(version.url)?.into(),
                ),
                (
                    term("advertised"),
                    Literal::from(version.advertised).into(),
                ),
            ];
            for (predicate, object) in fields {
                output
                    .write(Quad::new(
                        id.clone(),
                        predicate,
                        object,
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
        }
        Ok(format!(
            "repository-publications-v1:{revision}:{observed}"
        ))
    }
}
