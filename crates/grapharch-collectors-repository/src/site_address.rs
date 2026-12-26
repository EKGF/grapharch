//! Find the public address of a website that nobody stated: the platform
//! that builds and hosts it says so, or else GitHub Pages does.
//!
//! An address is only taken from a service that knows it. A guess would put
//! a wrong canonical URL on every page.
use {
    super::{
        forge_api::client::{Client, resolve},
        git_facts::GitFacts,
    },
    github_pages::GitHubPages,
    grapharch_core::{
        network::Network,
        publication_url::PublicationUrl,
        repository::forge::{ForgeKind, ForgeRepository},
    },
    host::Host,
    std::{fmt, path::Path},
};

mod github_pages;
mod host;
#[cfg(test)]
mod tests;

/// Looks up an environment variable.
type Environment = dyn Fn(&str) -> Option<String> + Send + Sync;

/// Finds the public address of a website.
pub struct SiteAddressFinder {
    network:     Network,
    environment: Box<Environment>,
}

/// Why the public address of a website is not known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnknownSiteAddress {
    /// The build is offline and no hosting platform states the address.
    Offline,
    /// The source is in no Git repository, so nothing shows that it is
    /// published at all.
    NotInRepository,
    /// The source has no repository on a forge that is asked for one.
    NoRepository,
    /// The repository has no GitHub Pages site.
    NoPages { repository: String },
    /// GitHub does not give this build the address of the Pages site.
    PagesNotReadable { repository: String },
    /// The address could not be read.
    Unreadable { reason: String },
}

impl fmt::Display for UnknownSiteAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offline => {
                write!(
                    formatter,
                    "the build is offline and did not ask for it"
                )
            },
            Self::NotInRepository => {
                write!(formatter, "the source is in no Git repository")
            },
            Self::NoRepository => {
                write!(
                    formatter,
                    "no hosting platform states it and the source has no \
                     repository on GitHub"
                )
            },
            Self::NoPages { repository } => {
                write!(formatter, "{repository} has no GitHub Pages site")
            },
            Self::PagesNotReadable { repository } => {
                write!(
                    formatter,
                    "the GitHub Pages address of {repository} needs a \
                     GITHUB_TOKEN with the permission \"pages: read\""
                )
            },
            Self::Unreadable { reason } => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for UnknownSiteAddress {}

impl UnknownSiteAddress {
    fn unreadable(error: &anyhow::Error) -> Self {
        Self::Unreadable { reason: format!("{error:#}") }
    }
}

impl SiteAddressFinder {
    /// Use the process environment for hosting platforms, API locations and
    /// tokens.
    pub fn new(network: Network) -> Self {
        Self::with_environment(network, |name| std::env::var(name).ok())
    }

    pub(crate) fn with_environment(
        network: Network,
        environment: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self { network, environment: Box::new(environment) }
    }

    /// The address of the website built from `source`, whose repository is
    /// the one its Git remote `origin` names.
    pub async fn of_source(
        &self,
        source: &Path,
    ) -> Result<PublicationUrl, UnknownSiteAddress> {
        if let Some(address) = self.hosted()? {
            return Ok(address);
        }
        let origin = GitFacts::discover(source)
            .await
            .map_err(|error| UnknownSiteAddress::unreadable(&error))?
            .ok_or(UnknownSiteAddress::NotInRepository)?
            .origin
            .ok_or(UnknownSiteAddress::NoRepository)?;
        self.pages(&origin).await
    }

    /// The address of the website that `repository` publishes.
    pub async fn of_repository(
        &self,
        repository: &ForgeRepository,
    ) -> Result<PublicationUrl, UnknownSiteAddress> {
        if let Some(address) = self.hosted()? {
            return Ok(address);
        }
        self.pages(repository).await
    }

    fn hosted(&self) -> Result<Option<PublicationUrl>, UnknownSiteAddress> {
        Host::address(&*self.environment)
            .map_err(|error| UnknownSiteAddress::unreadable(&error))
    }

    async fn pages(
        &self,
        repository: &ForgeRepository,
    ) -> Result<PublicationUrl, UnknownSiteAddress> {
        // GitLab gives the address of a Pages site only to its maintainers;
        // a GitLab job knows it from its environment.
        if repository.kind() != ForgeKind::GitHub {
            return Err(UnknownSiteAddress::NoRepository);
        }
        if self.network.is_offline() {
            return Err(UnknownSiteAddress::Offline);
        }
        let (api, client) =
            resolve(&self.network, repository, &*self.environment)
                .map_err(|error| UnknownSiteAddress::unreadable(&error))?;
        // The token is for the API only, never for the published site.
        let visitor = Client::new(&self.network, None)
            .map_err(|error| UnknownSiteAddress::unreadable(&error))?;
        GitHubPages {
            api:     api.base(),
            client:  &client,
            visitor: &visitor,
        }
        .address(repository)
        .await
    }
}
