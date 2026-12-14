//! The hosting record of an RDF renderer target, kept in the publication
//! manifest.
use {
    super::owned_file::COORDINATION,
    grapharch_core::rdf_target::{NegotiatedPath, PublishedRdfFile},
    serde::{Deserialize, Serialize},
    std::path::{Path, PathBuf},
};

/// What an RDF target's manifest adds for hosting: paths are relative to the
/// output root, as declared destinations are.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RdfPublication {
    pub destination: String,
    pub files:       Vec<PublishedRdfFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub negotiation: Option<NegotiationRecord>,
}

/// A negotiated path and the entry document it serves by default.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NegotiationRecord {
    pub path: NegotiatedPath,
    pub html: String,
}

impl RdfPublication {
    /// The directory of an output root holding each RDF target's current
    /// manifest, one `<key>.yaml` per target.
    pub fn index(root: &Path) -> PathBuf {
        root.join(COORDINATION).join("targets")
    }
}
