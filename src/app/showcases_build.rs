//! A showcase of a whole Git repository, built from a checkout of it by the
//! same code, with the same settings and defaults, as `grapharch build`.
use {
    super::{
        gallery::{GalleryMemory, PublishedCase},
        quick_build::{BuildOptions, BuildRequest},
        showcase_configuration::ShowcaseConfiguration,
    },
    anyhow::{Context, Result, bail, ensure},
    grapharch_collectors_git::git::RemoteRevision,
    grapharch_core::{build_policy::BuildPolicy, network::Network},
    std::path::Path,
};

/// The GraphArch settings of a repository-build showcase.
const SETTINGS: &[&str] = &["gitRepository", "gitRef", "gitCommit"];
/// The documentation graph of a build with one publication.
const GRAPH: &str = "documentation.nq";

/// The repository of a showcase, and which of its commits are shown.
pub(super) struct RepositoryBuild {
    repository: String,
    /// The branch or `HEAD` whose newest commit the published gallery shows.
    follows:    Option<String>,
    /// The commit that a change of GraphArch is verified with.
    fixed:      String,
}

impl RepositoryBuild {
    pub(super) fn read(configuration: &ShowcaseConfiguration) -> Result<Self> {
        configuration.accept_only("repository-build", SETTINGS)?;
        let follows = configuration.optional_text("gitRef")?;
        ensure!(
            follows.as_ref().is_none_or(|reference| {
                !reference.is_empty() &&
                    reference.len() <= 1024 &&
                    !reference.chars().any(char::is_control)
            }),
            "the ga:gitRef of showcase {} must be a nonempty bounded reference",
            configuration.id()
        );
        Ok(Self {
            repository: configuration.text("gitRepository")?,
            follows,
            fixed: configuration.commit("gitCommit", "showcase commit")?,
        })
    }

    pub(super) fn repository(&self) -> &str { &self.repository }

    pub(super) fn follows(&self) -> Option<&str> { self.follows.as_deref() }

    pub(super) fn fixed(&self) -> &str { &self.fixed }

    /// Fetch what `reference` names now, or its copy in the cache when the
    /// build is offline.
    pub(super) async fn fetch(
        &self,
        reference: &str,
        cache: &Path,
        network: &Network,
    ) -> Result<RemoteRevision> {
        RemoteRevision::fetch(network, &self.repository, reference, cache).await
    }

    /// Build `revision` in the empty directory `output`.
    pub(super) async fn publish(
        &self,
        revision: &RemoteRevision,
        output: &Path,
        network: &Network,
    ) -> Result<PublishedCase> {
        // The checkout is needed until everything is written.
        let checkout = tempfile::tempdir()?;
        revision.check_out(checkout.path()).await?;
        let site = Box::pin(
            BuildRequest {
                source:  checkout.path().to_owned(),
                output:  Some(output.to_owned()),
                options: BuildOptions {
                    preview: network.is_preview(),
                    network: Some(network.clone()),
                    gallery: GalleryMemory::refused(),
                    ..BuildOptions::default()
                },
            }
            .publish(BuildPolicy::Lenient),
        )
        .await?;
        if let Some(failures) = site.failures() {
            bail!("{failures}")
        }
        site.ensure_complete()?;
        ensure!(
            async_fs_io::try_exists(output.join(GRAPH)).await?,
            "{} publishes several targets with a graph each, but a showcase \
             has one graph",
            self.repository
        );
        PublishedCase::built(site).context("a build publishes something")
    }
}
