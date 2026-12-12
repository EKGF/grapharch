//! The site overlay's PDF grouping: `ga:pdfGranularity` and
//! `ga:pdfTermBound`.
use {
    crate::publication::core::{namespace::term, view::RevisionView},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

/// The largest unit ontology PDFs are grouped into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::publication::app::quick_build) enum PdfGranularity {
    /// One PDF per ontology IRI (`ga:PerOntology`).
    Ontology,
    /// Up to one PDF per module (`ga:PerModule`).
    Module,
    /// Up to one PDF per family (`ga:PerFamily`), the default.
    #[default]
    Family,
}

impl PdfGranularity {
    fn from_term(value: &Term) -> Result<Self> {
        for granularity in [Self::Ontology, Self::Module, Self::Family] {
            if *value == Term::from(granularity.node()) {
                return Ok(granularity);
            }
        }
        bail!(
            "ga:pdfGranularity must be ga:PerOntology, ga:PerModule or \
             ga:PerFamily, not {value}"
        )
    }

    /// The granularity's individual in the GraphArch vocabulary.
    pub(in crate::publication::app::quick_build) fn node(self) -> NamedNode {
        term(match self {
            Self::Ontology => "PerOntology",
            Self::Module => "PerModule",
            Self::Family => "PerFamily",
        })
    }
}

/// How far, and within what size, a site groups its ontology PDFs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PdfPolicy {
    pub(in crate::publication::app::quick_build) granularity: PdfGranularity,
    /// The most terms a grouped PDF may hold.
    pub(in crate::publication::app::quick_build) bound:       usize,
}

impl Default for PdfPolicy {
    fn default() -> Self {
        Self {
            granularity: PdfGranularity::default(),
            bound:       Self::DEFAULT_BOUND,
        }
    }
}

impl PdfPolicy {
    /// The default bound: a few hundred pages of term reference.
    pub(in crate::publication::app::quick_build) const DEFAULT_BOUND: usize =
        1500;
    /// The largest bound an overlay may set.
    const MAX_BOUND: usize = 1_000_000;

    /// The policy the overlay `profile` declares.
    pub(in crate::publication::app::quick_build) async fn read(
        view: &RevisionView,
        profile: &NamedNode,
    ) -> Result<Self> {
        let granularity = match view.optional(profile, "pdfGranularity").await?
        {
            None => PdfGranularity::default(),
            Some(value) => PdfGranularity::from_term(&value)?,
        };
        let bound = match view.optional(profile, "pdfTermBound").await? {
            None => Self::DEFAULT_BOUND,
            Some(Term::Literal(value)) => {
                let bound: usize = value.value().parse().map_err(|_| {
                    anyhow::anyhow!(
                        "ga:pdfTermBound must be a positive integer, not {}",
                        value.value()
                    )
                })?;
                ensure!(
                    (1..=Self::MAX_BOUND).contains(&bound),
                    "ga:pdfTermBound must be between 1 and {}",
                    Self::MAX_BOUND
                );
                bound
            },
            Some(other) => {
                bail!("ga:pdfTermBound must be an integer, not {other}")
            },
        };
        Ok(Self { granularity, bound })
    }
}
