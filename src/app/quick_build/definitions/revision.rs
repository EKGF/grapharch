//! The revisions of its content that a project or target publishes
//! (`ga:contentRevision`): each builds the declared targets from one Git
//! reference of the repository. Without them a specification has one edition,
//! the current commit.
use {
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::view::RevisionView,
    oxrdf::{NamedNode, Term},
};

/// Most revisions a project or target publishes.
const MAX_REVISIONS: usize = 16;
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

/// One revision of the content, which is one version of a specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app::quick_build) struct ContentRevision {
    /// The Git reference whose commit supplies the content.
    pub(in crate::app::quick_build) reference:   String,
    /// The definitions file, at the current commit, that controls the build;
    /// the one that declares the revision when unset.
    pub(in crate::app::quick_build) definitions: Option<String>,
    pub(in crate::app::quick_build) label:       EditionLabel,
}

impl ContentRevision {
    /// Every `ga:contentRevision` of `owner`, a project or target, in the
    /// order of the version cards.
    pub(in crate::app::quick_build) async fn read_all(
        view: &RevisionView,
        owner: &NamedNode,
    ) -> Result<Vec<Self>> {
        let mut revisions = Vec::new();
        let mut rows = view.objects(owner, "contentRevision").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                revisions.len() < MAX_REVISIONS,
                "{owner} declares more than {MAX_REVISIONS} content revisions"
            );
            revisions.push(match &row["value"] {
                Term::Literal(reference)
                    if !reference.value().trim().is_empty() =>
                {
                    Self::of(reference.value())
                },
                Term::NamedNode(revision) => Self::read(view, revision).await?,
                other => {
                    bail!(
                        "{owner} ga:contentRevision must be a Git reference \
                         or name a ga:ContentRevision, not {other}"
                    )
                },
            });
        }
        revisions.sort_by(|a, b| {
            let key =
                |revision: &Self| revision.label.order.unwrap_or(u32::MAX);
            (key(a), &a.reference).cmp(&(key(b), &b.reference))
        });
        Ok(revisions)
    }

    /// The revision at `reference`, which is also its title.
    fn of(reference: &str) -> Self {
        Self {
            reference:   reference.to_owned(),
            definitions: None,
            label:       EditionLabel {
                title: Self::title(reference),
                ..EditionLabel::default()
            },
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
        let title = text(
            "dct:title",
            view.optional_by(version, &dct("title")).await?,
        )?
        .unwrap_or_else(|| Self::title(&reference));
        Ok(Self {
            reference,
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
        })
    }

    /// Two versions of the specification `slug` need different folders.
    pub(super) fn check_places(versions: &[Self], slug: &str) -> Result<()> {
        for (index, version) in versions.iter().enumerate() {
            let place = version.slug();
            if let Some(other) =
                versions[..index].iter().find(|other| other.slug() == place)
            {
                bail!(
                    "the Git references {} and {} would both be published at \
                     {}{slug}/{place}/",
                    other.reference,
                    version.reference,
                    super::placement::SPECS_FOLDER
                );
            }
        }
        Ok(())
    }

    /// The version's folder name beneath its specification.
    pub(in crate::app::quick_build) fn slug(&self) -> String {
        grapharch_core::page::slug(&self.reference)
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
            "overlay {overlay} has ga:specificationVersion, which \
             ga:contentRevision replaces: state each version on the \
             ga:Project of the specification, as `ga:contentRevision \
             \"develop\"` or with a ga:ContentRevision that has a ga:gitRef"
        );
        Ok(())
    }
}
