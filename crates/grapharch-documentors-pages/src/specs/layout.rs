//! How the Specs chapter presents its specifications: a level with a single
//! choice is skipped.
use {
    super::{
        model::{EditionRoute, Specification, Specifications},
        page::{self, CardPage},
    },
    anyhow::Result,
};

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
        let landing = specifications.landing();
        Ok(match specifications.as_slice() {
            [] => Self::Absent,
            [only] => {
                match only.editions.as_slice() {
                    [edition] => Self::Direct(edition.route.clone()),
                    _ => {
                        Self::Pages {
                            landing:  page::editions(
                                landing.to_owned(),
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
                        landing.to_owned(),
                        label,
                        several,
                        specifications.ontology_family(),
                    )?,
                    editions: several
                        .iter()
                        .filter(|specification| {
                            specification.editions.len() > 1
                        })
                        .map(|specification| {
                            Self::versions(landing, specification)
                        })
                        .collect::<Result<_>>()?,
                }
            },
        })
    }

    fn versions(
        landing: &str,
        specification: &Specification,
    ) -> Result<CardPage> {
        page::editions(
            format!("{landing}{}/", specification.slug),
            &specification.title,
            specification,
        )
    }
}
