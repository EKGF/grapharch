//! Hosting platforms that tell a build the public address of its website.
use {
    anyhow::{Context, Result},
    grapharch_core::publication_url::PublicationUrl,
};

/// A platform that states the lasting address of a website, not only the
/// address of one deployment. Cloudflare Pages states only the latter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Host {
    /// `GRAPHARCH_SITE_URL`: an earlier step found the address, as the
    /// GraphArch action does.
    EarlierStep,
    Netlify,
    Vercel,
    ReadTheDocs,
    /// GitLab states an address to every job of a project with Pages; only
    /// the job named `pages` deploys there.
    GitLabPages,
}

impl Host {
    const ALL: [Self; 5] = [
        Self::EarlierStep,
        Self::Netlify,
        Self::Vercel,
        Self::ReadTheDocs,
        Self::GitLabPages,
    ];

    /// The address that the first platform found in `environment` states.
    pub(super) fn address(
        environment: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Option<PublicationUrl>> {
        let set = |name: &str| {
            environment(name).filter(|value| !value.trim().is_empty())
        };
        Self::ALL
            .into_iter()
            .filter(|host| host.builds(&set))
            .find_map(|host| set(host.variable()).map(|value| (host, value)))
            .map(|(host, value)| {
                host.url(value.trim()).with_context(|| {
                    format!("{} is not an address", host.variable())
                })
            })
            .transpose()
    }

    /// Whether this platform runs the build.
    fn builds(self, set: &dyn Fn(&str) -> Option<String>) -> bool {
        match self {
            Self::EarlierStep => true,
            Self::Netlify => set("NETLIFY").is_some(),
            Self::Vercel => set("VERCEL").is_some(),
            Self::ReadTheDocs => set("READTHEDOCS").is_some(),
            Self::GitLabPages => {
                set("CI_JOB_NAME").is_some_and(|name| name == "pages")
            },
        }
    }

    fn variable(self) -> &'static str {
        match self {
            Self::EarlierStep => "GRAPHARCH_SITE_URL",
            Self::Netlify => "URL",
            Self::Vercel => "VERCEL_PROJECT_PRODUCTION_URL",
            Self::ReadTheDocs => "READTHEDOCS_CANONICAL_URL",
            Self::GitLabPages => "CI_PAGES_URL",
        }
    }

    fn url(self, value: &str) -> Result<PublicationUrl> {
        match self {
            // Vercel states a domain without a scheme.
            Self::Vercel => {
                PublicationUrl::of_directory(&format!("https://{value}"))
            },
            Self::EarlierStep |
            Self::Netlify |
            Self::ReadTheDocs |
            Self::GitLabPages => PublicationUrl::of_directory(value),
        }
    }
}
