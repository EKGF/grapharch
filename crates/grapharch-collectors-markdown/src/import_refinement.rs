//! What hints change about a website that another tool configures. The
//! importer states nothing that a hint replaces, and lists no page that a
//! hint leaves out.
use {
    anyhow::Result,
    grapharch_core::{
        source_discovery::exclusions::{EntryKind, SourceExclusions},
        writer::ContributionStream,
    },
    oxrdf::{NamedNode, NamedOrBlankNode, Quad},
    sha2::{Digest, Sha256},
    std::{collections::BTreeSet, path::Path},
};

/// The refinement of one import. The default one changes nothing.
#[derive(Clone, Debug, Default)]
pub struct ImportRefinement {
    /// The properties of the website that hints state.
    // bounded: the statements of the hints.
    replaced: BTreeSet<NamedNode>,
    exclusions: SourceExclusions,
}

/// The resources of the website that an importer describes.
#[derive(Clone, Copy)]
pub(crate) struct ImportedWebsite<'a> {
    pub(crate) project: &'a NamedNode,
    pub(crate) target:  &'a NamedNode,
    pub(crate) profile: &'a NamedNode,
}

/// The contribution of an importer, without what the refinement replaces.
pub(crate) struct ImportStream<'a> {
    pub(crate) stream:     &'a mut ContributionStream,
    pub(crate) website:    ImportedWebsite<'a>,
    pub(crate) refinement: &'a ImportRefinement,
}

impl ImportRefinement {
    pub fn new(
        replaced: BTreeSet<NamedNode>,
        exclusions: SourceExclusions,
    ) -> Self {
        Self { replaced, exclusions }
    }

    /// Whether a hint states `property` of the website.
    pub(crate) fn replaces(&self, property: &NamedNode) -> bool {
        self.replaced.contains(property)
    }

    /// Whether a hint leaves out the file at `path`.
    pub(crate) fn excludes(&self, path: &Path) -> bool {
        self.exclusions.excludes(path, EntryKind::File)
    }

    /// `revision` of an import, which differs by what hints replace.
    pub(crate) fn revision(&self, revision: String) -> String {
        if self.replaced.is_empty() {
            return revision;
        }
        let mut digest = Sha256::new();
        for property in &self.replaced {
            digest.update(property.as_str().as_bytes());
            digest.update([0]);
        }
        format!("{revision}:{}", hex::encode(digest.finalize()))
    }
}

impl ImportStream<'_> {
    pub(crate) async fn write(&mut self, quad: Quad) -> Result<()> {
        let ImportedWebsite { project, target, profile } = self.website;
        let about_the_website = matches!(
            &quad.subject,
            NamedOrBlankNode::NamedNode(subject)
                if [project, target, profile].contains(&subject)
        );
        if about_the_website && self.refinement.replaces(&quad.predicate) {
            return Ok(());
        }
        self.stream.write(quad).await
    }
}
