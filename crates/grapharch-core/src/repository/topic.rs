//! Canonical information architecture shared by collection and presentation.
use {crate::dataset::identity, oxrdf::NamedNode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Topic {
    Releases,
    Packages,
    Licensing,
    Contributing,
    Contributors,
    Authors,
    History,
    Overview,
}
impl Topic {
    pub const ALL: [Self; 7] = [
        Self::Releases,
        Self::Packages,
        Self::Licensing,
        Self::Contributing,
        Self::Contributors,
        Self::Authors,
        Self::History,
    ];
    /// The overview and [`Self::ALL`].
    pub const EVERY: [Self; 8] = [
        Self::Overview,
        Self::Releases,
        Self::Packages,
        Self::Licensing,
        Self::Contributing,
        Self::Contributors,
        Self::Authors,
        Self::History,
    ];

    /// The page of this topic on the website `target`.
    pub fn report(self, target: &NamedNode) -> NamedNode {
        identity("repository-report", &[
            target.as_str(),
            self.slug(),
        ])
    }

    /// The address of this topic's page in the chapter's `folder`, such as
    /// `repository/`.
    pub fn address(self, folder: &str) -> String {
        match self {
            Self::Overview => folder.to_owned(),
            topic => format!("{folder}{}/", topic.slug()),
        }
    }

    /// The address without an authored page that has one of the chapter's.
    pub fn usual_address(self) -> String { self.address("repository/") }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Releases => "releases",
            Self::Packages => "packages",
            Self::Licensing => "licensing",
            Self::Contributing => "contributing",
            Self::Contributors => "contributors",
            Self::Authors => "authors",
            Self::History => "history",
            Self::Overview => "overview",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Releases => "Releases",
            Self::Packages => "Packages & downloads",
            Self::Licensing => "Licensing & copyright",
            Self::Contributing => "Contributing",
            Self::Contributors => "Contributors",
            Self::Authors => "Authors",
            Self::History => "History",
            Self::Overview => "Overview",
        }
    }

    pub fn term(self) -> &'static str {
        match self {
            Self::Releases => "RepositoryReleases",
            Self::Packages => "RepositoryPackages",
            Self::Licensing => "RepositoryLicensing",
            Self::Contributing => "RepositoryContributing",
            Self::Contributors => "RepositoryContributors",
            Self::Authors => "RepositoryAuthors",
            Self::History => "RepositoryHistory",
            Self::Overview => "RepositoryOverview",
        }
    }

    pub fn heading(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "license" |
            "licence" |
            "licensing" |
            "copyright" |
            "license and copyright" => Some(Self::Licensing),
            "contributing" | "contribution guide" => Some(Self::Contributing),
            "contributors" => Some(Self::Contributors),
            "authors" => Some(Self::Authors),
            "history" => Some(Self::History),
            "changelog" | "release history" | "releases" => {
                Some(Self::Releases)
            },
            "packages and downloads" => Some(Self::Packages),
            _ => None,
        }
    }

    /// Conventional credit documents in repository roots and documentation
    /// trees.
    pub fn authored(source: &str) -> Option<Self> {
        let mut source = source.to_ascii_lowercase();
        // The names of MDX pages are those of Markdown pages.
        if source.ends_with(".mdx") {
            source.pop();
        }
        let source = source.strip_prefix("docs/").unwrap_or(&source);
        let path = source.strip_prefix("about/").unwrap_or(source);
        match path {
            "authors.md" | "author.md" | "author/index.md" |
            "authors/index.md" => Some(Self::Authors),
            "contributors.md" | "contributors/index.md" => {
                Some(Self::Contributors)
            },
            "history.md" | "history/index.md" => Some(Self::History),
            "index.md" if path != source => Some(Self::Overview),
            _ if path.ends_with(".md") &&
                ["author/", "authors/"].iter().any(|prefix| {
                    path.strip_prefix(prefix)
                        .is_some_and(|name| !name.contains('/'))
                }) =>
            {
                Some(Self::Authors)
            },
            _ => None,
        }
    }
}
