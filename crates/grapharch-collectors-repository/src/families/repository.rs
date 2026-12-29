//! The repositories of an owner, reduced to those that a website may name.
use {
    super::{super::forge_api::Visibility, Audience, FamiliesRoot, Profile},
    grapharch_core::repository::forge::ForgeRepository,
    serde::{Deserialize, Serialize},
};

/// The repository that holds the settings of its owner.
pub(super) const OWNER_SETTINGS: &str = ".github";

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
    /// `repository` as a root lists it, without an answer of the forge.
    pub(super) fn listed(repository: &ForgeRepository) -> Self {
        Self {
            name:        repository.name().to_owned(),
            description: None,
            homepage:    None,
            visibility:  None,
            fork:        false,
            archived:    false,
            definitions: None,
            families:    None,
            heading:     None,
        }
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
    /// The one that describes the families.
    pub(super) root:       FamiliesRoot,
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
        self.publishes(repository) ||
            self.holds(&self.listed, repository) ||
            (self.root.named && self.is_root(repository))
    }

    /// Whether `repository` describes the families.
    pub(super) fn is_root(&self, repository: &Repository) -> bool {
        self.holds(
            std::slice::from_ref(&self.root.repository),
            repository,
        )
    }

    /// Whether the website's own repository describes the families.
    pub(super) fn are_root(&self) -> bool { self.root.is(&self.owner) }
}

/// Where the repositories of a listing come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Basis {
    /// The forge listed those of the owner.
    Owner,
    /// The root lists them, and the forge answered for each.
    Members,
    /// The root lists them, and no forge was asked.
    Stated,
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
    basis:        Basis,
    /// How many members the forge does not show. They have no names here.
    unseen:       usize,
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
            basis: Basis::Owner,
            unseen: 0,
        }
        .within(audience, own)
    }

    /// The repositories that the root lists, which say nothing themselves:
    /// the root decides which of them a website names.
    pub(super) fn stated(repositories: Vec<Repository>) -> Self {
        Self {
            audience: Audience::Private,
            profile: Profile::default(),
            repositories,
            basis: Basis::Stated,
            unseen: 0,
        }
    }

    /// This listing as the forge's answer about the members of a root.
    pub(super) fn of_members(mut self, unseen: usize) -> Self {
        self.basis = Basis::Members;
        self.unseen = unseen;
        self
    }

    pub(super) fn basis(&self) -> Basis { self.basis }

    pub(super) fn unseen(&self) -> usize { self.unseen }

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

    /// Whether everybody can read the root that describes the families.
    pub(super) fn has_public_root(&self, own: &OwnRepositories) -> bool {
        self.repositories.iter().any(|repository| {
            own.is_root(repository) &&
                repository.visibility == Some(Visibility::Public)
        })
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

    /// The text of the root that describes the families, if it has one.
    pub(super) fn families(&self, own: &OwnRepositories) -> Option<&str> {
        self.repositories
            .iter()
            .find(|repository| own.is_root(repository))?
            .families
            .as_deref()
    }
}
