//! The configurable number of distinct prefix bindings one website's RDF
//! source files may declare. Every shortened IRI searches all bindings, so
//! the limit bounds the memory and the render time they cost.
use {
    anyhow::{Result, bail, ensure},
    grapharch_core::view::RevisionView,
    oxrdf::{NamedNode, Term},
    std::{fmt, str::FromStr},
};

/// The most distinct (prefix, namespace) bindings a website may declare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrefixLimit(usize);

impl PrefixLimit {
    /// Admits FIBO, LCC and OMG Commons together, which declare 623.
    pub const DEFAULT: Self = Self(1024);
    /// For the files of one ontology, which the limit of the website covers
    /// already.
    pub const HIGHEST: Self = Self(Self::MAX);
    /// The highest limit a website may set.
    pub(crate) const MAX: usize = 16_384;
    /// The property of a project or site overlay that sets the limit.
    pub const SETTING: &'static str = "maxSourcePrefixes";

    /// A limit of `value` bindings, from 1 to [`Self::MAX`].
    pub fn try_new(value: usize) -> Result<Self> {
        ensure!(
            (1..=Self::MAX).contains(&value),
            "the source prefix limit must be between 1 and {}, not {value}",
            Self::MAX
        );
        Ok(Self(value))
    }

    /// The limit `subject`, a project or site overlay, declares.
    pub async fn read(
        view: &RevisionView,
        subject: &NamedNode,
    ) -> Result<Option<Self>> {
        match view.optional(subject, Self::SETTING).await? {
            None => Ok(None),
            Some(Term::Literal(value)) => {
                value.value().parse().map(Some).map_err(|error| {
                    anyhow::anyhow!("{subject} ga:{}: {error}", Self::SETTING)
                })
            },
            Some(other) => {
                bail!(
                    "{subject} ga:{} must be an integer literal, not {other}",
                    Self::SETTING
                )
            },
        }
    }

    /// The number of bindings.
    pub(crate) fn get(self) -> usize { self.0 }
}

impl Default for PrefixLimit {
    fn default() -> Self { Self::DEFAULT }
}

impl FromStr for PrefixLimit {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        Self::try_new(value.parse().map_err(|_| {
            anyhow::anyhow!(
                "the source prefix limit must be a positive integer, not \
                 {value}"
            )
        })?)
    }
}

impl fmt::Display for PrefixLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}
