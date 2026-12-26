//! The revisions of its content that a project or target publishes
//! (`ga:contentRevision`): each builds the declared targets from one Git
//! reference of the repository. Without them a specification has one edition,
//! the current commit.
use {
    super::aliases::RouteAlias,
    anyhow::{Context, Result, bail, ensure},
    grapharch_collectors_repository::OpenPullRequest,
    grapharch_core::{namespace, view::RevisionView},
    oxrdf::{NamedNode, Term},
};

/// Most revisions a project or target publishes.
pub(super) const MAX_REVISIONS: usize = 16;
const DCT: &str = "http://purl.org/dc/terms/";

/// How a version's card presents it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::app::quick_build) struct EditionLabel {
    pub(in crate::app::quick_build) title:       String,
    pub(in crate::app::quick_build) description: Option<String>,
    pub(in crate::app::quick_build) status:      Option<String>,
    pub(in crate::app::quick_build) icon:        Option<(String, String)>,
    pub(in crate::app::quick_build) order:       Option<u32>,
}

/// Where a revision's content is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RevisionSource {
    /// A declared branch, tag or commit.
    Reference(String),
    /// The head of an open pull request.
    PullRequest { number: u64, commit: String },
}

/// The revisions that a project or target publishes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::app::quick_build) struct ContentRevisions {
    /// In the order of the version cards.
    // bounded: MAX_REVISIONS.
    pub(super) declared: Vec<ContentRevision>,
    /// Every open pull request too (`ga:OpenPullRequests`).
    pub(super) pull_requests: bool,
}

impl ContentRevisions {
    /// The `ga:contentRevision`s of `owner`, a project or target.
    pub(in crate::app::quick_build) async fn read(
        view: &RevisionView,
        owner: &NamedNode,
    ) -> Result<Self> {
        let mut revisions = Self::default();
        let mut rows = view.objects(owner, "contentRevision").await?;
        while let Some(row) = rows.next().await? {
            let revision = match &row["value"] {
                Term::Literal(reference)
                    if !reference.value().trim().is_empty() =>
                {
                    ContentRevision::of(reference.value())
                },
                Term::NamedNode(open)
                    if *open == namespace::term("OpenPullRequests") =>
                {
                    revisions.pull_requests = true;
                    continue;
                },
                Term::NamedNode(revision) => {
                    ContentRevision::read(view, revision).await?
                },
                other => {
                    bail!(
                        "{owner} ga:contentRevision must be a Git reference, \
                         ga:OpenPullRequests or a ga:ContentRevision, not \
                         {other}"
                    )
                },
            };
            ensure!(
                revisions.declared.len() < MAX_REVISIONS,
                "{owner} declares more than {MAX_REVISIONS} content revisions"
            );
            revisions.declared.push(revision);
        }
        revisions.declared.sort_by(|a, b| {
            let key = |revision: &ContentRevision| {
                revision.label.order.unwrap_or(u32::MAX)
            };
            (key(a), a.reference()).cmp(&(key(b), b.reference()))
        });
        Ok(revisions)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.declared.is_empty() && !self.pull_requests
    }

    pub(super) fn contains(&self, revision: &ContentRevision) -> bool {
        match revision.source {
            RevisionSource::Reference(_) => {
                self.declared
                    .iter()
                    .any(|declared| declared.source == revision.source)
            },
            RevisionSource::PullRequest { .. } => self.pull_requests,
        }
    }
}

/// One revision of the content, which is one version of a specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app::quick_build) struct ContentRevision {
    pub(super) source:                           RevisionSource,
    /// The definitions file, at the current commit, that controls the build;
    /// the one that declares the revision when unset.
    pub(in crate::app::quick_build) definitions: Option<String>,
    pub(in crate::app::quick_build) label:       EditionLabel,
    /// The resource that describes the revision, and where it says that the
    /// version is published (`ga:thisVersion`).
    pub(super) address:                          Option<(NamedNode, url::Url)>,
    /// Further website addresses of the version (`ga:routeAlias`).
    pub(super) aliases:                          Vec<RouteAlias>,
}

impl ContentRevision {
    /// The revision at `reference`, which is also its title.
    fn of(reference: &str) -> Self {
        Self {
            source:      RevisionSource::Reference(reference.to_owned()),
            definitions: None,
            label:       EditionLabel {
                title: Self::title(reference),
                ..EditionLabel::default()
            },
            address:     None,
            aliases:     Vec::new(),
        }
    }

    fn title(reference: &str) -> String {
        reference
            .strip_prefix("origin/")
            .unwrap_or(reference)
            .to_owned()
    }

    async fn read(view: &RevisionView, version: &NamedNode) -> Result<Self> {
        ensure!(
            view.has_type(version, "ContentRevision").await?,
            "{version} must be a ga:ContentRevision"
        );
        let text = |name: &str,
                    value: Option<Term>|
         -> Result<Option<String>> {
            match value {
                None => Ok(None),
                Some(Term::Literal(value))
                    if !value.value().trim().is_empty() =>
                {
                    Ok(Some(value.value().to_owned()))
                },
                Some(_) => bail!("{version} {name} must be a nonempty literal"),
            }
        };
        let dct =
            |local: &str| NamedNode::new_unchecked(format!("{DCT}{local}"));
        let icon = match (
            text(
                "ga:iconName",
                view.optional(version, "iconName").await?,
            )?,
            text(
                "ga:iconTone",
                view.optional(version, "iconTone").await?,
            )?,
        ) {
            (None, None) => None,
            (Some(name), Some(tone)) => Some((name, tone)),
            _ => {
                bail!("{version} declares ga:iconName and ga:iconTone together")
            },
        };
        let reference = text(
            "ga:gitRef",
            view.optional(version, "gitRef").await?,
        )?
        .with_context(|| format!("{version} needs ga:gitRef"))?;
        let aliases = RouteAlias::read(view, version).await?;
        ensure!(
            aliases.iter().all(|alias| alias.website().is_some()),
            "{version} ga:routeAlias is a website address, which starts with \
             a /"
        );
        ensure!(
            aliases.iter().all(|alias| alias.website() != Some("")),
            "{version} ga:routeAlias \"/\" is the address of the website's \
             own home page"
        );
        let title = text(
            "dct:title",
            view.optional_by(version, &dct("title")).await?,
        )?
        .unwrap_or_else(|| Self::title(&reference));
        Ok(Self {
            source: RevisionSource::Reference(reference),
            definitions: text(
                "ga:definitions",
                view.optional(version, "definitions").await?,
            )?,
            label: EditionLabel {
                title,
                description: text(
                    "dct:description",
                    view.optional_by(version, &dct("description")).await?,
                )?,
                status: text(
                    "ga:publicationStatus",
                    view.optional(version, "publicationStatus").await?,
                )?,
                order: match view.optional(version, "order").await? {
                    None => None,
                    Some(order) => {
                        Some(grapharch_core::validation::unsigned(
                            &order,
                            "version order",
                        )?)
                    },
                },
                icon,
            },
            address: super::project::published_address(
                view,
                version,
                "thisVersion",
            )
            .await?
            .map(|address| (version.clone(), address)),
            aliases,
        })
    }

    /// The version's folder name beneath its specification.
    pub(in crate::app::quick_build) fn slug(&self) -> String {
        match &self.source {
            RevisionSource::Reference(reference) => {
                grapharch_core::page::slug(reference)
            },
            RevisionSource::PullRequest { number, .. } => {
                format!("pr-{number}")
            },
        }
    }

    /// Whether it is the preview of an open pull request.
    pub(super) fn is_preview(&self) -> bool {
        matches!(self.source, RevisionSource::PullRequest { .. })
    }

    /// The preview of an open pull request.
    pub(super) fn preview(request: &OpenPullRequest) -> Self {
        Self {
            source:      RevisionSource::PullRequest {
                number: request.number,
                commit: request.commit.clone(),
            },
            definitions: None,
            label:       EditionLabel {
                title:       format!(
                    "PR #{}: {}",
                    request.number,
                    request.title.trim()
                ),
                description: Some(format!(
                    "Preview build of the {} branch.",
                    request.branch
                )),
                status:      Some("Preview".to_owned()),
                icon:        Some(("clock".to_owned(), "muted".to_owned())),
                order:       None,
            },
            address:     None,
            aliases:     Vec::new(),
        }
    }

    /// The Git reference that names the revision's exact commit.
    pub(super) fn reference(&self) -> &str {
        match &self.source {
            RevisionSource::Reference(reference) => reference,
            RevisionSource::PullRequest { commit, .. } => commit,
        }
    }

    /// The pull request that this revision previews.
    pub(super) fn pull_request(&self) -> Option<u64> {
        match self.source {
            RevisionSource::Reference(_) => None,
            RevisionSource::PullRequest { number, .. } => Some(number),
        }
    }

    /// Whether this is the declared version of `branch`.
    pub(super) fn names_branch(&self, branch: &str) -> bool {
        match &self.source {
            RevisionSource::Reference(reference) => {
                reference.strip_prefix("origin/").unwrap_or(reference) == branch
            },
            RevisionSource::PullRequest { .. } => false,
        }
    }
}

/// The check for `ga:specificationVersion`, which `ga:contentRevision`
/// replaced: an overlay that still has it would lose its versions.
pub(in crate::app::quick_build) struct RetiredVersions;

impl RetiredVersions {
    pub(in crate::app::quick_build) async fn refuse(
        view: &RevisionView,
        overlay: &NamedNode,
    ) -> Result<()> {
        ensure!(
            view.objects(overlay, "specificationVersion")
                .await?
                .next()
                .await?
                .is_none(),
            "{overlay} has ga:specificationVersion, which ga:contentRevision \
             replaces: state each version on the ga:Project of the \
             specification, as `ga:contentRevision \"develop\"` or with a \
             ga:ContentRevision that has a ga:gitRef"
        );
        Ok(())
    }
}
