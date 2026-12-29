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
        Basis,
        FamiliesRoot,
        GitHubOwner,
        Groups,
        KeptListing,
        Listing,
        ListingCache,
        LocalRoot,
        Members,
        Menu,
        OwnRepositories,
        Owner,
        Repository,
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

/// Stable diagnostic code of a root repository and members that do not name
/// each other.
pub const FAMILY_MEMBERS_MISMATCH: &str = "family-members-mismatch";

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
    /// Where the root is on this machine.
    local:       Option<LocalRoot>,
    /// Why the root that the repository states is not usable.
    misstated:   Option<String>,
    environment: Box<Environment>,
}

impl RepositoryFamilies {
    /// The most repositories that a project names.
    pub(super) const MAX_LISTED: usize = 256;
    /// The most repositories without a family that a message names.
    const NAMED: usize = 20;

    /// Record the menu of the website of `project`, which is built from
    /// `source`. With a `checkout` of the root repository, that decides which
    /// repositories the menu has, and no forge is asked. A build that must
    /// not ask a forge otherwise has no menu.
    pub async fn collect(
        source: &Path,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        access: ForgeAccess,
        checkout: Option<&Path>,
    ) -> Result<()> {
        if access == ForgeAccess::Never {
            return Ok(());
        }
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await?,
        );
        let environment = |name: &str| std::env::var(name).ok();
        match Self::find(source, &view, project, checkout, environment).await? {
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
        checkout: Option<&Path>,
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
        let definitions = async_fs_io::read_string_bounded_if_exists(
            &root.join(DEFINITIONS),
            MAX_DEFINITIONS_BYTES,
        )
        .await
        .unwrap_or_default();
        let (families_root, misstated) =
            match Self::root(root, definitions.as_deref(), &owner).await {
                Ok(root) => (root, None),
                Err(error) => {
                    (
                        FamiliesRoot::of_owner(&owner)?,
                        Some(format!("{error:#}")),
                    )
                },
            };
        let local = match checkout {
            Some(checkout) => Some(LocalRoot::Given(checkout.to_owned())),
            None => {
                families_root
                    .is(&owner)
                    .then(|| LocalRoot::Own(root.to_owned()))
            },
        };
        Ok(Some(Self {
            project: project.clone(),
            own: OwnRepositories {
                owner,
                publishing,
                listed: Self::listed(view, project).await?,
                root: families_root,
            },
            definitions,
            local,
            misstated,
            environment: Box::new(environment),
        }))
    }

    /// The root that `definitions` name, else the repository itself when its
    /// own families file lists members, else the one of the owner.
    async fn root(
        clone: &Path,
        definitions: Option<&str>,
        owner: &ForgeRepository,
    ) -> Result<FamiliesRoot> {
        // Definitions that are not valid state nothing, as in a menu.
        let stated = match definitions {
            Some(text) => {
                Statements::parse(text, owner.web_url().as_str())
                    .await
                    .unwrap_or_default()
            },
            None => Statements::default(),
        };
        if let Some(root) = FamiliesRoot::stated(&stated, owner)? {
            return Ok(root);
        }
        let own = FamiliesRoot { repository: owner.clone(), named: true };
        if let Ok(Some(text)) =
            LocalRoot::Own(clone.to_owned()).families().await &&
            let Ok(file) = own.parse(&text).await &&
            !Members::read(&file, &own)?.is_empty()
        {
            return Ok(own);
        }
        FamiliesRoot::of_owner(owner)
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
        if let Some(reason) = &self.misstated {
            bail!("{reason}")
        }
        // Only a checkout that somebody gives decides without the forge.
        if let Some(local @ LocalRoot::Given(_)) = &self.local {
            return self.stated(local).await;
        }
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

    /// The repositories that the root lists in its files on this machine.
    async fn stated(&self, local: &LocalRoot) -> Result<Listing> {
        let root = &self.own.root;
        let text = local.families().await?.with_context(|| {
            format!(
                "the checkout of the root repository has no {}",
                FamiliesRoot::FILE
            )
        })?;
        let members = Members::read(&root.parse(&text).await?, root)?;
        // A checkout of another repository says nothing about this one.
        ensure!(
            !members.is_empty(),
            "{} in the checkout lists no ga:memberRepository of {}",
            FamiliesRoot::FILE,
            root.repository.path()
        );
        let mut described = Repository::listed(&root.repository);
        described.families = Some(text);
        let listed = members
            .repositories
            .iter()
            .filter(|member| !root.is(member))
            .map(Repository::listed);
        Ok(Listing::stated(
            std::iter::once(described).chain(listed).collect(), /* bounded: `Members::MAX`. */
        ))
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
        let listing = if self.own.root.named {
            // Its own copy can be newer than the one on the forge.
            let families = match &self.local {
                Some(local) => local.families().await?,
                None => None,
            };
            owner.members(audience, families).await?
        } else {
            owner.listing(audience).await?
        };
        // The file of a root names all members, also those that the website
        // may not name. Only a public one has told everybody already.
        if self.own.root.named && !listing.has_public_root(&self.own) {
            return Ok(listing);
        }
        if let Err(error) = cache.store(&listing).await {
            tracing::debug!("the repository families are not kept: {error:#}");
        }
        Ok(listing)
    }

    /// Whether a reader expects a menu: the project's own definitions state a
    /// family or a root, or the build has a checkout of a root.
    async fn expects_menu(&self) -> bool {
        if self.own.root.named ||
            self.misstated.is_some() ||
            matches!(self.local, Some(LocalRoot::Given(_)))
        {
            return true;
        }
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
        if self.expects_menu().await {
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
                     read the repositories, or give a checkout of the root \
                     repository with --families-checkout",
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

    /// The first of `names`, and how many more there are.
    fn some_of(names: &[String]) -> String {
        let named = names.len().min(Self::NAMED);
        let first = names[..named].join(", ");
        match names.len() - named {
            0 => first,
            more => format!("{first} and {more} more"),
        }
    }

    /// Report where the root and its members do not name each other. Those
    /// that the website may not name are only counted.
    async fn mismatches(
        &self,
        listing: &Listing,
        members: &Members,
        strangers: &[String],
        output: &mut ContributionStream,
    ) -> Result<()> {
        let root = &self.own.root;
        let path = root.repository.path();
        let mut found: Vec<(String, String)> = Vec::new(); // bounded: four.
        if !strangers.is_empty() {
            found.push((
                format!(
                    "the menu of repository families leaves out repositories \
                     that {path} lists and that do not name it as their root: \
                     {}",
                    Self::some_of(strangers)
                ),
                format!(
                    "State ga:familiesRepository <{}> on the address of the \
                     repository in its {DEFINITIONS}, or take it off the list \
                     in {}",
                    root.repository.web_url(),
                    root.place()
                ),
            ));
        }
        if !self.own.are_root() && !members.hold(&self.own.owner) {
            found.push((
                format!(
                    "the menu of repository families leaves out {}, because \
                     its root repository {path} does not list it",
                    self.own.owner.path()
                ),
                format!(
                    "Add it with ga:memberRepository on the address of the \
                     root in {}",
                    root.place()
                ),
            ));
        }
        if listing.unseen() > 0 {
            found.push((
                format!(
                    "the menu of repository families leaves out some \
                     repositories ({}) that {path} lists, because the token \
                     of this build cannot read them",
                    listing.unseen()
                ),
                "Build with a GITHUB_TOKEN that can read them, or give a \
                 checkout of the root repository with --families-checkout"
                    .into(),
            ));
        }
        if members.unusable > 0 {
            found.push((
                format!(
                    "{} values of ga:memberRepository in the families file of \
                     {path} are not used: they are not addresses of \
                     repositories of the same owner",
                    members.unusable
                ),
                "Use addresses such as https://github.com/owner/name".into(),
            ));
        }
        for (message, suggestion) in found {
            self.report(
                output,
                Diagnostic::new(
                    Severity::Info,
                    FAMILY_MEMBERS_MISMATCH,
                    message,
                    self.project.as_str(),
                )
                .suggest(suggestion),
            )
            .await?;
        }
        Ok(())
    }

    async fn unclassified(
        &self,
        names: &[String],
        basis: Basis,
        output: &mut ContributionStream,
    ) -> Result<()> {
        if names.is_empty() {
            return Ok(());
        }
        self.report(
            output,
            Diagnostic::new(
                Severity::Info,
                REPOSITORIES_WITHOUT_FAMILY,
                format!(
                    "the menu of repository families leaves out repositories \
                     of {} that state no family: {}",
                    self.own.owner.namespace(),
                    Self::some_of(names)
                ),
                self.project.as_str(),
            )
            .suggest(
                if basis == Basis::Owner {
                    "State artgov:inFamily on the address of the repository in \
                     its .grapharch/grapharch.ttl"
                        .to_owned()
                } else {
                    format!(
                        "State artgov:inFamily on the address of the \
                         repository in its .grapharch/grapharch.ttl, and for \
                         builds with a checkout of the root repository in {}",
                        self.own.root.place()
                    )
                },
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
            .suggest(format!(
                "State rdfs:label on the authority in {}",
                self.own.root.place()
            )),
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
        let root = &self.own.root;
        let Some(text) = listing.families(&self.own) else {
            if !root.named {
                return Ok("repository-families-none-v1".into());
            }
            // Which of the two it is could tell that a repository exists.
            let error = anyhow::anyhow!(
                "the root repository has no {}, or the readers of the website \
                 may not know that repository",
                FamiliesRoot::FILE
            );
            return self.unavailable(&error, output).await;
        };
        let file = match root.parse(text).await {
            Ok(file) => file,
            Err(error) => return self.unavailable(&error, output).await,
        };
        let groups = Groups::read(&file);
        let owner = Owner::new(&self.own.owner, listing.profile())
            .context("the owner has no address")?;
        if let Some(definitions) = &self.definitions {
            listing.define(&self.own, definitions);
        }
        let menu = Menu::new(&listing, &file, &groups, &self.own).await;
        self.unclassified(&menu.unclassified, listing.basis(), output)
            .await?;
        if listing.basis() != Basis::Owner {
            let members = Members::read(&file, root)?;
            self.mismatches(&listing, &members, &menu.strangers, output)
                .await?;
        }
        self.unnamed(&menu.unnamed, output).await?;
        let record = MenuRecord::new(&self.project, &owner, root, &file, &menu);
        let revision = record.revision();
        for quad in record.into_quads() {
            output.write(quad).await?;
        }
        Ok(revision)
    }
}
