//! Explicitly configured specification versions: each builds the project
//! its definitions declare from one Git reference of the repository. Without
//! them a specification has one edition, the current commit.
use {
    anyhow::{Result, bail, ensure},
    grapharch_core::view::RevisionView,
    oxrdf::{NamedNode, Term},
};

/// Most versions an overlay declares.
const MAX_VERSIONS: usize = 16;
const DCT: &str = "http://purl.org/dc/terms/";

/// How a version's card presents it.
#[derive(Clone, Debug, Default)]
pub(in crate::app::quick_build) struct EditionLabel {
    pub(in crate::app::quick_build) title:       String,
    pub(in crate::app::quick_build) description: Option<String>,
    pub(in crate::app::quick_build) status:      Option<String>,
    pub(in crate::app::quick_build) icon:        Option<(String, String)>,
    pub(in crate::app::quick_build) order:       Option<u32>,
}

/// One `ga:SpecificationVersion` of an overlay.
#[derive(Clone, Debug)]
pub(in crate::app::quick_build) struct VersionDeclaration {
    /// The Git reference whose commit supplies the content.
    pub(in crate::app::quick_build) reference:   String,
    /// The definitions file, at the current commit, that controls the build.
    pub(in crate::app::quick_build) definitions: String,
    pub(in crate::app::quick_build) label:       EditionLabel,
}

impl VersionDeclaration {
    /// Every version `overlay` declares with `ga:specificationVersion`.
    pub(in crate::app::quick_build) async fn read_all(
        view: &RevisionView,
        overlay: &NamedNode,
    ) -> Result<Vec<Self>> {
        let mut versions = Vec::new();
        let mut rows = view.objects(overlay, "specificationVersion").await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(version) = &row["value"] else {
                bail!("{overlay} ga:specificationVersion must name an IRI")
            };
            ensure!(
                versions.len() < MAX_VERSIONS,
                "{overlay} declares more than {MAX_VERSIONS} versions"
            );
            versions.push(Self::read(view, version).await?);
        }
        Ok(versions)
    }

    async fn read(view: &RevisionView, version: &NamedNode) -> Result<Self> {
        ensure!(
            view.has_type(version, "SpecificationVersion").await?,
            "{version} must be a ga:SpecificationVersion"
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
        let required = |name: &str, value: Option<String>| {
            value.ok_or_else(|| anyhow::anyhow!("{version} needs {name}"))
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
        Ok(Self {
            reference:   required(
                "ga:gitRef",
                text(
                    "ga:gitRef",
                    view.optional(version, "gitRef").await?,
                )?,
            )?,
            definitions: required(
                "ga:definitions",
                text(
                    "ga:definitions",
                    view.optional(version, "definitions").await?,
                )?,
            )?,
            label:       EditionLabel {
                title: required(
                    "dct:title",
                    text(
                        "dct:title",
                        view.optional_by(version, &dct("title")).await?,
                    )?,
                )?,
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
    pub(super) fn check_places(versions: &[&Self], slug: &str) -> Result<()> {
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
