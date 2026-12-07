//! How the Specs chapter presents its specifications: a level with a single
//! choice is skipped.
use {
    super::{
        model::{Specification, Specifications},
        page::{self, CardPage},
        route::EditionRoute,
    },
    anyhow::Result,
};

/// The website route of the Specs landing page.
pub(super) const LANDING: &str =
    crate::publication::stable_route::SPECIFICATIONS;

/// The Specs pages of one website.
pub(super) enum Layout {
    /// No specification: no Specs tab.
    Absent,
    /// One specification with one edition: the tab opens the edition.
    Direct(EditionRoute),
    /// A landing page, then a page per specification with several editions.
    Pages {
        landing:  CardPage,
        // bounded: one per listed specification.
        editions: Vec<CardPage>,
    },
}

impl Layout {
    pub(super) fn of(
        specifications: &Specifications,
        label: &str,
    ) -> Result<Self> {
        Ok(match specifications.as_slice() {
            [] => Self::Absent,
            [only] => {
                match only.editions.as_slice() {
                    [edition] => Self::Direct(edition.route.clone()),
                    _ => {
                        Self::Pages {
                            landing:  page::editions(
                                LANDING.to_owned(),
                                &only.title,
                                only,
                            )?,
                            editions: Vec::new(),
                        }
                    },
                }
            },
            several => {
                Self::Pages {
                    landing:  page::specifications(
                        LANDING.to_owned(),
                        label,
                        several,
                        specifications.ontology_family(),
                    )?,
                    editions: several
                        .iter()
                        .filter(|specification| {
                            specification.editions.len() > 1
                        })
                        .map(Self::versions)
                        .collect::<Result<_>>()?,
                }
            },
        })
    }

    fn versions(specification: &Specification) -> Result<CardPage> {
        page::editions(
            format!("{LANDING}{}/", specification.slug),
            &specification.title,
            specification,
        )
    }
}
