//! The repositories of an owner, reduced to those that a website may name.
use {
    super::{super::forge_api::Visibility, Audience, Profile},
    grapharch_core::repository::forge::ForgeRepository,
    serde::{Deserialize, Serialize},
};

/// The repository that holds the settings of its owner.
const OWNER_SETTINGS: &str = ".github";

/// One repository as its owner's listing describes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Repository {
    pub(super) name:        String,
    pub(super) description: Option<String>,
    pub(super) homepage:    Option<String>,
    /// `None` when the forge gives a value that is not known here.
    pub(super) visibility:  Option<Visibility>,
    pub(super) fork:        bool,
    pub(super) archived:    bool,
    /// The text of `.grapharch/grapharch.ttl`.
    pub(super) definitions: Option<String>,
    /// The text of `.grapharch/families.ttl`.
    pub(super) families:    Option<String>,
    /// The title at the top of `README.md`.
    pub(super) heading:     Option<String>,
}

impl Repository {
    pub(super) fn is_owner_settings(&self) -> bool {
        self.name.eq_ignore_ascii_case(OWNER_SETTINGS)
    }

    /// Whether the menu can offer it: it is the owner's own work, and in use.
    pub(super) fn is_offered(&self) -> bool {
        !self.fork &&
            !self.archived &&
            !self.name.to_ascii_lowercase().starts_with(OWNER_SETTINGS)
    }
}

/// The repositories that the project itself knows by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OwnRepositories {
    /// The owner whose families the website shows.
    pub(super) owner:      ForgeRepository,
    /// Those that the website is built from: the one that the project states
    /// and the one that its clone comes from.
    // bounded: two.
    pub(super) publishing: Vec<ForgeRepository>,
    /// Those that the project names with `ga:listedRepository`.
    // bounded: `RepositoryFamilies::MAX_LISTED`.
    pub(super) listed: Vec<ForgeRepository>,
}

impl OwnRepositories {
    fn holds(
        &self,
        repositories: &[ForgeRepository],
        repository: &Repository,
    ) -> bool {
        repositories.iter().any(|known| {
            known.kind() == self.owner.kind() &&
                known.host() == self.owner.host() &&
                known
                    .namespace()
                    .eq_ignore_ascii_case(self.owner.namespace()) &&
                known.name().eq_ignore_ascii_case(&repository.name)
        })
    }

    /// Whether the website is built from `repository`.
    pub(super) fn publishes(&self, repository: &Repository) -> bool {
        self.holds(&self.publishing, repository)
    }

    fn names(&self, repository: &Repository) -> bool {
        self.publishes(repository) || self.holds(&self.listed, repository)
    }
}

/// The repositories that one website may name. Nothing else about the others
/// is kept, not even in the cache.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Listing {
    audience:     Audience,
    /// The owner of all of them, whose profile is public.
    profile:      Profile,
    // bounded: `GitHubOwner::MAX_REPOSITORIES`.
    repositories: Vec<Repository>,
}

impl Listing {
    pub(super) fn new(
        repositories: Vec<Repository>,
        audience: Audience,
        own: &OwnRepositories,
    ) -> Self {
        Self {
            audience,
            profile: Profile::default(),
            repositories,
        }
        .within(audience, own)
    }

    pub(super) fn with_profile(mut self, profile: Profile) -> Self {
        self.profile = profile;
        self
    }

    pub(super) fn profile(&self) -> &Profile { &self.profile }

    /// This listing for `audience`, which can be wider than its own.
    pub(super) fn within(
        mut self,
        audience: Audience,
        own: &OwnRepositories,
    ) -> Self {
        self.repositories.retain(|repository| {
            audience.admits(repository.visibility, own.names(repository))
        });
        self.audience = audience;
        self
    }

    /// Whether it holds everything that a website for `audience` may name.
    pub(super) fn covers(&self, audience: Audience) -> bool {
        self.audience >= audience
    }

    pub(super) fn repositories(&self) -> &[Repository] { &self.repositories }

    /// Use `definitions` for the repository that the website is built from.
    pub(super) fn define(&mut self, own: &OwnRepositories, definitions: &str) {
        for repository in &mut self.repositories {
            if repository.name.eq_ignore_ascii_case(own.owner.name()) {
                repository.definitions = Some(definitions.to_owned());
            }
        }
    }

    /// The text that describes the owner's families, if it has one.
    pub(super) fn families(&self) -> Option<&str> {
        self.repositories
            .iter()
            .find(|repository| repository.is_owner_settings())?
            .families
            .as_deref()
    }
}
