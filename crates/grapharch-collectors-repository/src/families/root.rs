//! The root repository of a website's families: the one whose
//! `.grapharch/families.ttl` describes them. It is the `.github` repository of
//! the owner, unless the repository names another with
//! `ga:familiesRepository`. A named root lists its member repositories, so
//! that the owner's other repositories are never asked for.
use {
    super::{Statements, repository::OWNER_SETTINGS},
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::{
        namespace::NAMESPACE,
        repository::forge::{ForgeKind, ForgeRepository},
    },
    oxrdf::NamedNode,
};

/// The root of the families of one website.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FamiliesRoot {
    pub(super) repository: ForgeRepository,
    /// Whether the repository of the website names it, or is it.
    pub(super) named:      bool,
}

impl FamiliesRoot {
    /// The file of a root that describes the families.
    pub(super) const FILE: &str = ".grapharch/families.ttl";
    /// The property with which a repository names its root.
    const NAMES: &str = "familiesRepository";

    /// The `.github` repository of the owner of `repository`.
    pub(super) fn of_owner(repository: &ForgeRepository) -> Result<Self> {
        let address = format!(
            "https://{}/{}/{OWNER_SETTINGS}",
            repository.host(),
            repository.namespace()
        );
        Ok(Self {
            repository: ForgeRepository::from_remote(&address)?
                .context("the owner has no settings repository")?,
            named:      false,
        })
    }

    /// The root that `definitions`, the own statements of `repository`, name.
    pub(super) fn stated(
        definitions: &Statements,
        repository: &ForgeRepository,
    ) -> Result<Option<Self>> {
        let mut found: Option<ForgeRepository> = None;
        for value in Self::named_by(definitions, repository) {
            let root = ForgeRepository::from_remote(value.as_str())
                .ok()
                .flatten()
                .filter(|root| {
                    root.kind() == ForgeKind::GitHub &&
                        root.host() == repository.host() &&
                        root.namespace()
                            .eq_ignore_ascii_case(repository.namespace())
                })
                .context(
                    "ga:familiesRepository must be the address of a \
                     repository of the same owner, such as \
                     https://github.com/owner/name",
                )?;
            if let Some(other) = &found &&
                !other.same_repository(&root)
            {
                bail!("ga:familiesRepository names more than one repository")
            }
            found = Some(root);
        }
        Ok(found.map(|repository| Self { repository, named: true }))
    }

    /// Whether `definitions`, those of `repository`, name this root.
    pub(super) fn is_named_by(
        &self,
        definitions: &Statements,
        repository: &ForgeRepository,
    ) -> bool {
        Self::named_by(definitions, repository).iter().any(|value| {
            ForgeRepository::from_remote(value.as_str())
                .ok()
                .flatten()
                .is_some_and(|root| self.is(&root))
        })
    }

    fn named_by(
        definitions: &Statements,
        repository: &ForgeRepository,
    ) -> Vec<NamedNode> {
        let property = format!("{NAMESPACE}{}", Self::NAMES);
        definitions
            .spellings(repository)
            .iter()
            .flat_map(|subject| {
                definitions
                    .nodes(subject, &property)
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .collect() // bounded: the statements of one file.
    }

    pub(super) fn is(&self, repository: &ForgeRepository) -> bool {
        self.repository.same_repository(repository)
    }

    /// The base of the relative addresses in its families file.
    fn base(&self) -> String { format!("{}/", self.repository.web_url()) }

    /// The statements of `text`, its families file.
    pub(super) async fn parse(&self, text: &str) -> Result<Statements> {
        Statements::parse(text, &self.base())
            .await
            .context("the families file is not valid Turtle")
    }

    /// Where a person finds the families file.
    pub(super) fn place(&self) -> String {
        if self.named {
            format!("{} of {}", Self::FILE, self.repository.path())
        } else {
            format!("{} of the owner's .github repository", Self::FILE)
        }
    }
}

/// The repositories that a root lists with `ga:memberRepository`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Members {
    // bounded: MAX.
    pub(super) repositories: Vec<ForgeRepository>,
    /// How many values are not the address of a repository of the owner.
    pub(super) unusable:     usize,
}

impl Members {
    /// The most repositories that a root lists.
    pub(super) const MAX: usize = 1000;

    pub(super) fn read(
        families: &Statements,
        root: &FamiliesRoot,
    ) -> Result<Self> {
        let mut members = Self::default();
        let property = format!("{NAMESPACE}memberRepository");
        for subject in families.spellings(&root.repository) {
            for value in families.nodes(&subject, &property) {
                match ForgeRepository::from_remote(value.as_str())
                    .ok()
                    .flatten()
                    .filter(|member| {
                        member.host() == root.repository.host() &&
                            member.namespace().eq_ignore_ascii_case(
                                root.repository.namespace(),
                            )
                    }) {
                    Some(member) => members.repositories.push(member),
                    None => members.unusable += 1,
                }
            }
        }
        members
            .repositories
            .sort_by_key(|member| member.name().to_ascii_lowercase());
        members.repositories.dedup_by(|a, b| a.same_repository(b));
        ensure!(
            members.repositories.len() <= Self::MAX,
            "the root repository lists more than {} repositories",
            Self::MAX
        );
        Ok(members)
    }

    pub(super) fn hold(&self, repository: &ForgeRepository) -> bool {
        self.repositories
            .iter()
            .any(|member| member.same_repository(repository))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.repositories.is_empty() && self.unusable == 0
    }
}

/// Where the files of the root are on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum LocalRoot {
    /// A checkout that the command line gives. It is always used.
    Given(std::path::PathBuf),
    /// The website's own repository is the root. Its copy of the file can be
    /// newer than the one on the forge, which still says who can read what.
    Own(std::path::PathBuf),
}

impl LocalRoot {
    const MAX_BYTES: usize = 512 * 1024;

    /// The families file, or `None` when there is none.
    pub(super) async fn families(&self) -> Result<Option<String>> {
        let (Self::Given(directory) | Self::Own(directory)) = self;
        let path = directory.join(FamiliesRoot::FILE);
        async_fs_io::read_string_bounded_if_exists(&path, Self::MAX_BYTES)
            .await
            .ok()
            // A report that is published must not have a path of this machine.
            .with_context(|| format!("{} is not readable", FamiliesRoot::FILE))
    }
}
