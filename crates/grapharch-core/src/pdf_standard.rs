//! PDF conformance standards selected by IRI on a publication profile.
use {
    anyhow::{Result, bail},
    oxrdf::NamedNode,
};

/// A supported PDF conformance standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PdfStandard {
    /// ISO 14289-1, universal accessibility.
    Ua1,
}

impl PdfStandard {
    /// Resolve a standard definition by its exact RDF identity.
    pub fn from_node(node: &NamedNode) -> Result<Self> {
        Self::from_iri(node.as_str())
    }

    pub fn from_iri(iri: &str) -> Result<Self> {
        match iri {
            "https://ekgf.org/ontology/grapharch#PdfUa1" => Ok(Self::Ua1),
            other => bail!("unsupported PDF standard definition {other}"),
        }
    }

    pub fn iri(self) -> &'static str {
        match self {
            Self::Ua1 => "https://ekgf.org/ontology/grapharch#PdfUa1",
        }
    }
}
