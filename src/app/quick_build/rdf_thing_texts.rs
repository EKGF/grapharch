//! The texts about things, which give room first when the whole website
//! turns out to be larger than one may be.
use {
    super::foreign_terms::ForeignTerms,
    anyhow::Result,
    grapharch_collectors_markdown::GeneratedMarkdownFiles,
    grapharch_core::{
        dataset::Dataset,
        thing_limit::ThingLimit,
        writer::GraphWriter,
    },
    grapharch_documentors_things::{Output, Room, ThingPages, ThingTexts},
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, HashSet},
        sync::Arc,
    },
};

/// The things with pages, and what writes their texts again.
pub(super) struct WrittenThings {
    pub(super) pages:    ThingPages,
    pub(super) texts:    ThingTexts,
    /// What the source files state.
    pub(super) stated:   NamedNode,
    // bounded: the prefixes of the source files.
    pub(super) prefixes: Arc<BTreeMap<String, String>>,
    // bounded: the link index.
    pub(super) known:    Arc<HashSet<NamedNode>>,
    pub(super) foreign:  ForeignTerms,
}

impl WrittenThings {
    /// The Markdown of the texts.
    pub(super) fn bytes(&self) -> usize { self.texts.bytes() }

    /// The things whose pages show only a part of what is stated.
    pub(super) fn limit(&self) -> Option<ThingLimit> { self.texts.limit() }

    /// Shorten the longest texts until all together have `excess` bytes
    /// less.
    pub(super) async fn shorten(
        &mut self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        excess: usize,
    ) -> Result<()> {
        let all = self.bytes().saturating_sub(excess);
        let foreign = |iri: &NamedNode| self.foreign.contains(iri);
        Output {
            dataset,
            writer,
            project,
            snapshot: &self.stated,
            prefixes: &self.prefixes,
            known: &self.known,
            foreign: &foreign,
            markdown: &GeneratedMarkdownFiles,
            room: Room { bytes: all, entries: 0 },
        }
        .shorten(&self.pages, &mut self.texts, all)
        .await
    }
}
