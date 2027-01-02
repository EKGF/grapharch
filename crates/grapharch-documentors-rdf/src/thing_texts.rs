//! The texts about things, which give room first when the whole website
//! turns out to be larger than one may be.
use {
    super::foreign_terms::ForeignTerms,
    anyhow::Result,
    grapharch_core::{
        GeneratedMarkdown,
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
pub struct WrittenThings {
    pub pages:    ThingPages,
    pub texts:    ThingTexts,
    /// What the source files state.
    pub stated:   NamedNode,
    // bounded: the prefixes of the source files.
    pub prefixes: Arc<BTreeMap<String, String>>,
    // bounded: the link index.
    pub known:    Arc<HashSet<NamedNode>>,
    pub foreign:  ForeignTerms,
}

impl WrittenThings {
    /// The Markdown of the texts.
    pub fn bytes(&self) -> usize { self.texts.bytes() }

    /// The things whose pages show only a part of what is stated.
    pub fn limit(&self) -> Option<ThingLimit> { self.texts.limit() }

    /// Shorten the longest texts until all together have `excess` bytes
    /// less.
    pub async fn shorten(
        &mut self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        markdown: &dyn GeneratedMarkdown,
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
            markdown,
            room: Room { bytes: all, entries: 0 },
        }
        .shorten(&self.pages, &mut self.texts, all)
        .await
    }
}
