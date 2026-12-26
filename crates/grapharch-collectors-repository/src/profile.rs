//! Read-only evaluation of a declared GitHub repository settings profile.
use {
    super::{
        facts::{DiagnosticCode, RepositoryFacts},
        forge_api::{ForgeAccess, github_settings},
    },
    anyhow::{Context, Result, ensure},
    grapharch_core::{
        network::{Network, NetworkError},
        repository::forge::{ForgeKind, ForgeRepository},
    },
    jiff::Timestamp,
    serde::Deserialize,
    sha2::{Digest, Sha256},
    std::{collections::BTreeMap, path::Path},
    tokio::io::AsyncReadExt,
};

const DECLARATION: &str = ".github/repository-profile.toml";
const MAX_INPUT: u64 = 64 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    profile: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    profiles: BTreeMap<String, Profile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    owner:    String,
    fork:     bool,
    settings: BTreeMap<Setting, bool>,
}

macro_rules! settings {
    ($($variant:ident => $field:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
        #[serde(rename_all = "snake_case")]
        enum Setting { $($variant),+ }

        #[derive(Deserialize)]
        pub(crate) struct GitHubSettings {
            full_name: String,
            visibility: String,
            fork: bool,
            archived: bool,
            $($field: Option<bool>),+
        }

        impl Setting {
            fn key(self) -> &'static str {
                match self { $(Self::$variant => stringify!($field)),+ }
            }

            fn observed(self, github: &GitHubSettings) -> Option<bool> {
                match self { $(Self::$variant => github.$field),+ }
            }
        }
    };
}

settings! {
    HasIssues => has_issues,
    HasProjects => has_projects,
    HasWiki => has_wiki,
    HasDiscussions => has_discussions,
    AllowSquashMerge => allow_squash_merge,
    AllowMergeCommit => allow_merge_commit,
    AllowRebaseMerge => allow_rebase_merge,
    AllowAutoMerge => allow_auto_merge,
    DeleteBranchOnMerge => delete_branch_on_merge,
    AllowUpdateBranch => allow_update_branch,
}

#[derive(Clone, Debug)]
pub(crate) struct Observation {
    pub(crate) key:      &'static str,
    pub(crate) expected: bool,
    pub(crate) observed: Option<bool>,
}

#[derive(Clone, Debug)]
pub(crate) struct ProfileAudit {
    pub(crate) profile:       String,
    pub(crate) policy_sha256: String,
    pub(crate) observed_at:   Timestamp,
    pub(crate) settings:      Vec<Observation>, /* bounded: the variants of
                                                 * Setting. */
}

async fn read(file: tokio::fs::File) -> Result<String> {
    let mut contents = String::new();
    file.take(MAX_INPUT + 1)
        .read_to_string(&mut contents)
        .await?;
    ensure!(
        contents.len() as u64 <= MAX_INPUT,
        "profile input exceeds 64 KiB"
    );
    Ok(contents)
}

async fn assess(
    declaration: tokio::fs::File,
    forge: Option<&ForgeRepository>,
    (access, network): (ForgeAccess, &Network),
    environment: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<ProfileAudit> {
    let declaration: Declaration = toml::from_str(&read(declaration).await?)
        .map_err(|_| {
            anyhow::anyhow!("Invalid repository profile declaration")
        })?;
    ensure!(
        !declaration.profile.trim().is_empty(),
        "Empty repository profile name"
    );
    ensure!(
        access == ForgeAccess::Allowed && !network.is_offline(),
        "Repository settings were not checked in offline mode"
    );
    let forge = forge.context("Repository profile requires a GitHub origin")?;
    ensure!(
        forge.kind() == ForgeKind::GitHub,
        "Repository profile requires a GitHub origin"
    );
    let registry_path = environment("GRAPHARCH_REPOSITORY_PROFILES").context(
        "Set GRAPHARCH_REPOSITORY_PROFILES to the trusted policy file",
    )?;
    let source = read(
        tokio::fs::File::open(registry_path)
            .await
            .context("Cannot open repository profile policy")?,
    )
    .await?;
    let registry: Registry = toml::from_str(&source)
        .map_err(|_| anyhow::anyhow!("Invalid repository profile policy"))?;
    let profile = registry
        .profiles
        .get(&declaration.profile)
        .context("Declared repository profile is absent from the policy")?;
    ensure!(
        !profile.settings.is_empty(),
        "Selected repository profile specifies no settings"
    );
    let github = github_settings(network, forge, environment).await.map_err(
        |error| {
            match NetworkError::of(&error) {
                Some(limit @ NetworkError::RateLimited { .. }) => {
                    anyhow::anyhow!(
                        "GitHub repository settings could not be verified: \
                         {limit}"
                    )
                },
                _ => {
                    anyhow::anyhow!(
                        "GitHub repository settings could not be verified"
                    )
                },
            }
        },
    )?;
    ensure!(
        github.full_name.eq_ignore_ascii_case(&forge.path()),
        "GitHub returned settings for a different repository"
    );
    ensure!(
        github.visibility == "public" && !github.archived,
        "Profile auditing is available for active public repositories only"
    );
    ensure!(
        profile.owner.eq_ignore_ascii_case(forge.namespace()) &&
            profile.fork == github.fork,
        "Repository owner or fork status does not match its declared profile"
    );
    Ok(ProfileAudit {
        profile:       declaration.profile,
        policy_sha256: hex::encode(Sha256::digest(source.as_bytes())),
        observed_at:   Timestamp::now(),
        settings:      profile
            .settings
            .iter()
            .map(|(&key, &expected)| {
                Observation {
                    key: key.key(),
                    expected,
                    observed: key.observed(&github),
                }
            })
            .collect(),
    })
}

pub(super) async fn collect(
    root: &Path,
    facts: &mut RepositoryFacts,
    access: (ForgeAccess, &Network),
    environment: &(dyn Fn(&str) -> Option<String> + Sync),
) {
    let declaration = match tokio::fs::File::open(root.join(DECLARATION)).await
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            facts.record(
                DiagnosticCode::ProfileUnverified,
                format!("Cannot open repository profile declaration: {error}"),
            );
            return;
        },
    };
    let audit = match assess(
        declaration,
        facts.forge.as_ref(),
        access,
        environment,
    )
    .await
    {
        Ok(audit) => audit,
        Err(error) => {
            facts.record(
                DiagnosticCode::ProfileUnverified,
                error.to_string(),
            );
            return;
        },
    };
    for item in &audit.settings {
        match item.observed {
            Some(value) if value != item.expected => {
                facts.record(
                    DiagnosticCode::ProfileMismatch,
                    format!(
                        "Profile {} requires {} = {}; GitHub reports {}.",
                        audit.profile, item.key, item.expected, value
                    ),
                )
            },
            None => {
                facts.record(
                    DiagnosticCode::ProfileUnverified,
                    format!(
                        "GitHub did not report {} for profile {}.",
                        item.key, audit.profile
                    ),
                )
            },
            _ => {},
        }
    }
    facts.profile_audit = Some(audit);
}
