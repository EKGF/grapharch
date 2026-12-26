//! The address of a repository's GitHub Pages site.
use {
    super::UnknownSiteAddress,
    crate::forge_api::{
        Visibility,
        client::{Client, below},
        github::HEADERS,
    },
    anyhow::{Context, Result},
    grapharch_core::{
        publication_url::PublicationUrl,
        repository::forge::ForgeRepository,
    },
    serde::Deserialize,
    url::Url,
};

pub(super) struct GitHubPages<'a> {
    pub(super) api:     &'a Url,
    /// Asks the API, with a token when there is one.
    pub(super) client:  &'a Client,
    /// Visits the published site, without a token.
    pub(super) visitor: &'a Client,
}

#[derive(Deserialize)]
struct Pages {
    html_url: String,
}

#[derive(Deserialize)]
struct Repository {
    has_pages:  bool,
    visibility: Option<String>,
}

impl GitHubPages<'_> {
    pub(super) async fn address(
        &self,
        repository: &ForgeRepository,
    ) -> Result<PublicationUrl, UnknownSiteAddress> {
        let path = format!("repos/{}", repository.path());
        // GitHub answers this request only for some tokens. Its refusal is
        // no reason to stop: what follows needs no permission.
        if let Ok(Some(pages)) =
            self.read::<Pages>(&format!("{path}/pages")).await
        {
            return PublicationUrl::of_directory(&pages.html_url)
                .map_err(|error| UnknownSiteAddress::unreadable(&error));
        }
        let found = self
            .read::<Repository>(&path)
            .await
            .map_err(|error| UnknownSiteAddress::unreadable(&error))?
            // A private repository looks absent without a token.
            .ok_or_else(|| {
                UnknownSiteAddress::PagesNotReadable {
                    repository: repository.path(),
                }
            })?;
        if !found.has_pages {
            return Err(UnknownSiteAddress::NoPages {
                repository: repository.path(),
            });
        }
        // The Pages site of a private repository can have an address that
        // its name does not tell.
        if found.visibility.as_deref().and_then(Visibility::parse) !=
            Some(Visibility::Public)
        {
            return Err(UnknownSiteAddress::PagesNotReadable {
                repository: repository.path(),
            });
        }
        self.public(repository)
            .await
            .map_err(|error| UnknownSiteAddress::unreadable(&error))
    }

    async fn read<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
    ) -> Result<Option<T>> {
        let url = below(self.api, path)?;
        self.client
            .get(url.clone(), HEADERS)
            .await?
            .map(|body| {
                serde_json::from_slice(&body)
                    .with_context(|| format!("response of {url}"))
            })
            .transpose()
    }

    /// The public site at its `github.io` address, or at the custom domain
    /// that GitHub redirects that address to.
    async fn public(
        &self,
        repository: &ForgeRepository,
    ) -> Result<PublicationUrl> {
        let address = Self::default_address(repository)?;
        let moved = self.visitor.redirect(address.clone()).await?;
        PublicationUrl::of_directory(moved.unwrap_or(address).as_str())
    }

    /// `https://OWNER.github.io/NAME/`, or `https://OWNER.github.io/` for
    /// the repository that is itself named `OWNER.github.io`.
    pub(super) fn default_address(repository: &ForgeRepository) -> Result<Url> {
        let host = format!(
            "{}.github.io",
            repository.namespace().to_ascii_lowercase()
        );
        let url = if repository.name().eq_ignore_ascii_case(&host) {
            format!("https://{host}/")
        } else {
            format!("https://{host}/{}/", repository.name())
        };
        Ok(Url::parse(&url)?)
    }
}
