//! Which commit of a repository a showcase shows. The repository of a
//! showcase changes without GraphArch, so what its newest commit does must
//! not decide whether a change of GraphArch is good, nor whether its
//! documentation can be published.
use {
    super::{
        Case,
        case::{BuiltCase, CaseBuild},
    },
    crate::app::showcases_build::RepositoryBuild,
    anyhow::{Context, Result},
    grapharch_collectors_git::git::RemoteRevision,
};

/// Which commit is built of a repository that a showcase follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowcaseVersion {
    /// Its `ga:gitCommit`, so a failure is a fault of GraphArch.
    Fixed,
    /// The newest one, or its `ga:gitCommit` when that cannot be built.
    NewestOrFixed,
    /// The newest one, of only the showcases that follow a repository.
    Newest,
}

/// Why a showcase does not show the newest commit.
pub(super) struct NewestFailed(String);

impl NewestFailed {
    pub(super) fn message(&self) -> &str { &self.0 }
}

/// One showcase of a repository.
pub(super) struct FollowedCase<'a> {
    build: &'a CaseBuild<'a>,
    case:  &'a Case,
    of:    RepositoryBuild,
}

impl<'a> FollowedCase<'a> {
    pub(super) async fn read(
        build: &'a CaseBuild<'a>,
        case: &'a Case,
    ) -> Result<Self> {
        let source = build.source(case).await?;
        let of =
            RepositoryBuild::read(&super::configuration(case, &source).await?)?;
        Ok(Self { build, case, of })
    }

    pub(super) fn follows(&self) -> bool { self.of.follows().is_some() }

    pub(super) async fn built(
        &self,
        version: ShowcaseVersion,
    ) -> Result<BuiltCase> {
        let fixed = self.of.fixed();
        match (version, self.of.follows()) {
            (ShowcaseVersion::Fixed, _) | (_, None) => {
                self.at(&self.fetch(fixed).await?).await
            },
            (ShowcaseVersion::Newest, Some(reference)) => {
                let revision = self.fetch(reference).await?;
                self.at(&revision)
                    .await
                    .with_context(|| self.name(reference, Some(&revision)))
            },
            (ShowcaseVersion::NewestOrFixed, Some(reference)) => {
                self.newest_or_fixed(reference).await
            },
        }
    }

    async fn newest_or_fixed(&self, reference: &str) -> Result<BuiltCase> {
        let fixed = self.of.fixed();
        let (revision, error) = match self.fetch(reference).await {
            Err(error) => (None, error),
            Ok(revision) => {
                match self.at(&revision).await {
                    Ok(built) => return Ok(built),
                    // The same commit would only fail again.
                    Err(error) if revision.commit() == fixed => {
                        return Err(error);
                    },
                    Err(error) => (Some(revision), error),
                }
            },
        };
        let failed = format!(
            "{} could not be built: {error:#}",
            self.name(reference, revision.as_ref())
        );
        tracing::warn!("{failed}; the showcase shows commit {fixed}");
        let built = async { self.at(&self.fetch(fixed).await?).await }
            .await
            .with_context(|| {
                format!("{failed}; its fixed commit {fixed} failed too")
            })?;
        Ok(BuiltCase {
            newest_failed: Some(NewestFailed(format!(
                "the showcase shows the fixed commit {fixed}, because {failed}"
            ))),
            ..built
        })
    }

    fn name(
        &self,
        reference: &str,
        revision: Option<&RemoteRevision>,
    ) -> String {
        let repository = self.of.repository();
        match revision {
            Some(revision) => {
                format!(
                    "{reference} of {repository} (commit {})",
                    revision.commit()
                )
            },
            None => format!("{reference} of {repository}"),
        }
    }

    async fn fetch(&self, reference: &str) -> Result<RemoteRevision> {
        self.of
            .fetch(
                reference,
                &self.build.cache()?,
                self.build.network,
            )
            .await
    }

    /// Build one commit, in a directory without the output of another one.
    async fn at(&self, revision: &RemoteRevision) -> Result<BuiltCase> {
        let output = self.build.output(self.case).await?;
        let published = self
            .of
            .publish(revision, &output, self.build.network)
            .await?;
        self.build.collect(self.case, &output, published).await
    }
}

#[cfg(test)]
#[path = "gallery_versions_tests.rs"]
mod tests;
