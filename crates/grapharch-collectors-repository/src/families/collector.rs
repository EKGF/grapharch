//! Collects the menu of an owner's repository families for one website.
use {
    super::{
        super::{
            forge_api::{
                ForgeAccess,
                client::{Client, resolve},
            },
            git_facts::GitOrigin,
        },
        Audience,
        GitHubOwner,
        Groups,
        KeptListing,
        Listing,
        ListingCache,
        Menu,
        OwnRepositories,
        Owner,
        Statements,
        record::MenuRecord,
        statements::ARTGOV,
    },
    anyhow::{Context, Result, bail, ensure},
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        collect_all,
        dataset::Dataset,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity},
        network::Network,
        repository::forge::{ForgeKind, ForgeRepository},
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    oxrdf::{NamedNode, Term},
    std::{path::Path, sync::Arc},
};

/// Stable diagnostic code of a repository that states a family while the
/// owner's repositories could not be read.
pub const REPOSITORY_FAMILIES_UNAVAILABLE: &str =
    "repository-families-unavailable";

/// Stable diagnostic code of repositories that state no family.
pub const REPOSITORIES_WITHOUT_FAMILY: &str = "repositories-without-family";

/// Stable diagnostic code of an authority of families that has no name.
pub const AUTHORITY_WITHOUT_NAME: &str = "authority-without-name";

const PROCESSOR: &str = "urn:grapharch:repository-families";

/// The definitions file of a repository.
const DEFINITIONS: &str = ".grapharch/grapharch.ttl";
const MAX_DEFINITIONS_BYTES: usize = 512 * 1024;

/// Looks up an environment variable.
type Environment = dyn Fn(&str) -> Option<String> + Send + Sync;

/// The repository families of the owner of a website's repository.
pub struct RepositoryFamilies {
    project:     NamedNode,
    own:         OwnRepositories,
    /// The project's own definitions as they are on this machine, which can
    /// be newer than those on the forge.
    definitions: Option<String>,
    environment: Box<Environment>,
}

impl RepositoryFamilies {
    /// The most repositories that a project names.
    pub(super) const MAX_LISTED: usize = 256;
    /// The most repositories without a family that a message names.
    const NAMED: usize = 20;

    /// Record the menu of the website of `project`, which is built from
    /// `source`. A build that must not ask a forge has no menu.
    pub async fn collect(
        source: &Path,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        access: ForgeAccess,
    ) -> Result<()> {
        if access == ForgeAccess::Never {
            return Ok(());
        }
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await?,
        );
        let environment = |name: &str| std::env::var(name).ok();
        match Self::find(source, &view, project, environment).await? {
            Some(families) => {
                collect_all(
                    [Arc::new(families) as Arc<dyn Collector>],
                    writer,
                    1,
                )
                .await
            },
            None => Ok(()),
        }
    }

    /// The families that the website can show, or `None` when its repository
    /// is not on GitHub.
    pub(super) async fn find(
        source: &Path,
        view: &RevisionView,
        project: &NamedNode,
        environment: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Result<Option<Self>> {
        let stated = match view.optional(project, "repository").await? {
            Some(Term::NamedNode(repository)) => {
                ForgeRepository::from_remote(repository.as_str())
                    .ok()
                    .flatten()
            },
            _ => None,
        };
        let clone = GitOrigin::discover(source).await.unwrap_or_else(|error| {
            tracing::debug!("the Git origin is not readable: {error:#}");
            None
        });
        let mut publishing: Vec<ForgeRepository> = stated
            .into_iter()
            .chain(clone.as_ref().and_then(|clone| clone.origin.clone()))
            .collect(); // bounded: two.
        if let [stated, origin] = publishing.as_slice() &&
            stated.same_repository(origin)
        {
            publishing.truncate(1);
        }
        let Some(owner) = publishing
            .first()
            .filter(|owner| owner.kind() == ForgeKind::GitHub)
            .cloned()
        else {
            return Ok(None);
        };
        // An origin on another forge has no known visibility there, which
        // `GitHubOwner::audience` finds out: GitHub does not know it.
        let root = clone.as_ref().map_or(source, |clone| clone.root.as_path());
        Ok(Some(Self {
            project:     project.clone(),
            own:         OwnRepositories {
                owner,
                publishing,
                listed: Self::listed(view, project).await?,
            },
            definitions: async_fs_io::read_string_bounded_if_exists(
                &root.join(DEFINITIONS),
                MAX_DEFINITIONS_BYTES,
            )
            .await
            .unwrap_or_default(),
            environment: Box::new(environment),
        }))
    }

    /// The repositories that the project names with `ga:listedRepository`.
    async fn listed(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Vec<ForgeRepository>> {
        let mut listed = Vec::new(); // bounded: MAX_LISTED.
        let mut rows = view.objects(project, "listedRepository").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                listed.len() < Self::MAX_LISTED,
                "{project} names more than {} repositories with \
                 ga:listedRepository",
                Self::MAX_LISTED
            );
            let Term::NamedNode(repository) = &row["value"] else {
                bail!("ga:listedRepository must be the IRI of a repository")
            };
            listed.push(
                ForgeRepository::from_remote(repository.as_str())
                    .ok()
                    .flatten()
                    .with_context(|| {
                        format!(
                            "ga:listedRepository {repository} is not the \
                             address of a repository, such as \
                             https://github.com/owner/name"
                        )
                    })?,
            );
        }
        Ok(listed)
    }

    /// The repositories that the website may name.
    ///
    /// GitHub says for every build who can read the website. When it does not,
    /// the website counts as public, whatever an earlier build found.
    async fn listing(&self, network: &Network) -> Result<Listing> {
        let environment = &*self.environment;
        let (api, client) = resolve(network, &self.own.owner, environment)?;
        let cache = ListingCache::user(environment, api.base(), &self.own);
        let kept = cache.load().await;
        let asked =
            self.asked(&client, api.base(), &cache, kept.as_ref()).await;
        let error = match asked {
            Ok(listing) => return Ok(listing),
            Err(error) => error,
        };
        match kept {
            Some(kept) => {
                tracing::debug!(
                    "the repository families come from an earlier build: \
                     {error:#}"
                );
                Ok(kept.listing.within(Audience::Public, &self.own))
            },
            None => Err(error),
        }
    }

    async fn asked(
        &self,
        client: &Client,
        base: &url::Url,
        cache: &ListingCache,
        kept: Option<&KeptListing>,
    ) -> Result<Listing> {
        ensure!(
            client.has_token(),
            "GitHub lists repositories with their files only for a \
             GITHUB_TOKEN"
        );
        let owner = GitHubOwner::new(client, base, &self.own);
        let audience = owner.audience().await?;
        if let Some(kept) =
            kept.filter(|kept| kept.is_fresh() && kept.listing.covers(audience))
        {
            return Ok(kept.listing.clone().within(audience, &self.own));
        }
        let listing = owner.listing(audience).await?;
        if let Err(error) = cache.store(&listing).await {
            tracing::debug!("the repository families are not kept: {error:#}");
        }
        Ok(listing)
    }

    /// Whether the project's own definitions state a family, so that a reader
    /// expects a menu.
    async fn states_family(&self) -> bool {
        let Some(text) = &self.definitions else {
            return false;
        };
        let Ok(file) =
            Statements::parse(text, self.own.owner.web_url().as_str()).await
        else {
            return false;
        };
        file.spellings(&self.own.owner).iter().any(|subject| {
            ["inFamily", "inModule"].iter().any(|property| {
                file.nodes(subject, &format!("{ARTGOV}{property}"))
                    .next()
                    .is_some()
            })
        })
    }

    async fn unavailable(
        &self,
        error: &anyhow::Error,
        output: &mut ContributionStream,
    ) -> Result<String> {
        tracing::debug!("no repository families: {error:#}");
        if self.states_family().await {
            self.report(
                output,
                Diagnostic::new(
                    Severity::Info,
                    REPOSITORY_FAMILIES_UNAVAILABLE,
                    format!(
                        "the website has no menu of repository families and \
                         no default row for its organization, because the \
                         repositories of {} could not be read: {error:#}",
                        self.own.owner.namespace()
                    ),
                    self.project.as_str(),
                )
                .suggest(
                    "Build with network access and a GITHUB_TOKEN that can \
                     read the repositories",
                ),
            )
            .await?;
        }
        Ok("repository-families-unread-v1".into())
    }

    async fn report(
        &self,
        output: &mut ContributionStream,
        diagnostic: Diagnostic,
    ) -> Result<()> {
        Observer {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    self.project.as_str(),
        }
        .contribute(output, &self.project, diagnostic)
        .await
    }

    async fn unclassified(
        &self,
        names: &[String],
        output: &mut ContributionStream,
    ) -> Result<()> {
        if names.is_empty() {
            return Ok(());
        }
        let named = names.len().min(Self::NAMED);
        let more = match names.len() - named {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        self.report(
            output,
            Diagnostic::new(
                Severity::Info,
                REPOSITORIES_WITHOUT_FAMILY,
                format!(
                    "the menu of repository families leaves out repositories \
                     of {} that state no family: {}{more}",
                    self.own.owner.namespace(),
                    names[..named].join(", ")
                ),
                self.project.as_str(),
            )
            .suggest(
                "State artgov:inFamily on the address of the repository in \
                 its .grapharch/grapharch.ttl",
            ),
        )
        .await
    }

    async fn unnamed(
        &self,
        authorities: &[NamedNode],
        output: &mut ContributionStream,
    ) -> Result<()> {
        if authorities.is_empty() {
            return Ok(());
        }
        let named = authorities
            .iter()
            .map(NamedNode::as_str)
            .collect::<Vec<_>>() // bounded: the authorities of one file.
            .join(", ");
        self.report(
            output,
            Diagnostic::new(
                Severity::Info,
                AUTHORITY_WITHOUT_NAME,
                format!(
                    "the families file of {} gives no name to an authority \
                     that governs families: {named}",
                    self.own.owner.namespace()
                ),
                self.project.as_str(),
            )
            .suggest(
                "State rdfs:label on the authority in .grapharch/families.ttl \
                 of the owner's .github repository",
            ),
        )
        .await
    }
}

#[async_trait]
impl Collector for RepositoryFamilies {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    self.project.as_str(),
            describes: Described::Project,
        })
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let mut listing = match self.listing(output.network()).await {
            Ok(listing) => listing,
            Err(error) => return self.unavailable(&error, output).await,
        };
        let Some(text) = listing.families() else {
            return Ok("repository-families-none-v1".into());
        };
        let base = format!(
            "https://{}/{}/.github/",
            self.own.owner.host(),
            self.own.owner.namespace()
        );
        let file = match Statements::parse(text, &base)
            .await
            .context("the families file of the owner is not valid Turtle")
        {
            Ok(file) => file,
            Err(error) => return self.unavailable(&error, output).await,
        };
        let groups = Groups::read(&file);
        let owner = Owner::new(&self.own.owner, listing.profile())
            .context("the owner has no address")?;
        if let Some(definitions) = &self.definitions {
            listing.define(&self.own, definitions);
        }
        let menu = Menu::new(&listing, &groups, &self.own).await;
        self.unclassified(&menu.unclassified, output).await?;
        self.unnamed(&menu.unnamed, output).await?;
        let record = MenuRecord::new(&self.project, &owner, &file, &menu);
        let revision = record.revision();
        for quad in record.into_quads() {
            output.write(quad).await?;
        }
        Ok(revision)
    }
}
