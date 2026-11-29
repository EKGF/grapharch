//! Canonical information architecture shared by collection and presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Topic {
    Releases,
    Packages,
    Licensing,
    Contributing,
}
impl Topic {
    pub(crate) const ALL: [Self; 4] = [
        Self::Releases,
        Self::Packages,
        Self::Licensing,
        Self::Contributing,
    ];

    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Releases => "releases",
            Self::Packages => "packages",
            Self::Licensing => "licensing",
            Self::Contributing => "contributing",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Releases => "Releases",
            Self::Packages => "Packages & downloads",
            Self::Licensing => "Licensing & copyright",
            Self::Contributing => "Contributing",
        }
    }

    pub(crate) fn term(self) -> &'static str {
        match self {
            Self::Releases => "RepositoryReleases",
            Self::Packages => "RepositoryPackages",
            Self::Licensing => "RepositoryLicensing",
            Self::Contributing => "RepositoryContributing",
        }
    }

    pub(crate) fn heading(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "license" |
            "licence" |
            "licensing" |
            "copyright" |
            "license and copyright" => Some(Self::Licensing),
            "contributing" | "contribution guide" => Some(Self::Contributing),
            "changelog" | "release history" | "releases" => {
                Some(Self::Releases)
            },
            "packages and downloads" => Some(Self::Packages),
            _ => None,
        }
    }

    pub(crate) fn route(self) -> String {
        format!("repository/{}/", self.slug())
    }
}
