//! The edition that a build makes of what it publishes: the one that the site
//! overlay states, else the one that the CI run and Git give.
use {
    super::overlay::SiteOverlay,
    anyhow::Result,
    grapharch_collectors_repository::EditionEvidence,
    grapharch_core::{
        pdf_name::Edition,
        site_issue::SiteIssue,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

/// Most `ga:edition` values of an overlay that are read; more than one is a
/// mistake already.
const MAX_VALUES: usize = 4;

/// What the `ga:edition` of an overlay says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum StatedEdition {
    /// Nothing: GraphArch finds the edition.
    Unstated,
    Stated(Edition),
    /// No edition: the value, or several of them.
    Unusable(String),
}

impl StatedEdition {
    pub(super) async fn read(
        view: &RevisionView,
        overlay: &NamedNode,
    ) -> Result<Self> {
        let mut values = Vec::new(); // bounded: MAX_VALUES.
        let mut rows = view.objects(overlay, "edition").await?;
        while values.len() < MAX_VALUES &&
            let Some(row) = rows.next().await?
        {
            values.push(row["value"].clone());
        }
        Ok(match values.as_slice() {
            [] => Self::Unstated,
            [Term::Literal(value)] => {
                Edition::parse(value.value()).map_or_else(
                    |_| Self::Unusable(value.to_string()),
                    Self::Stated,
                )
            },
            values => {
                let mut values: Vec<_> =
                    values.iter().map(ToString::to_string).collect(); // bounded: MAX_VALUES.
                values.sort();
                Self::Unusable(values.join(" and "))
            },
        })
    }

    /// The problem with the statement in `file`, when it has one.
    pub(super) fn issue(&self, file: &str) -> Option<SiteIssue> {
        match self {
            Self::Unusable(value) => {
                Some(SiteIssue::InvalidEdition {
                    file:  file.to_owned(),
                    value: value.clone(),
                })
            },
            Self::Unstated | Self::Stated(_) => None,
        }
    }

    /// The edition of a build of `source`, refined by `overlay`.
    pub(super) async fn of_build(
        source: &Path,
        overlay: Option<&SiteOverlay>,
    ) -> Edition {
        match overlay.map(SiteOverlay::edition) {
            Some(Self::Stated(edition)) => edition.clone(),
            Some(Self::Unstated | Self::Unusable(_)) | None => {
                EditionEvidence::read(source).await.edition()
            },
        }
    }
}
