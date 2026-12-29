//! Pages that repeat what RDF files state about things.
use {
    super::{Catalog, Page},
    anyhow::Result,
    grapharch_core::{reference::Classification, view::RevisionView},
    oxrdf::NamedNode,
};

/// What a page shows of the things that RDF files describe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThingRole {
    /// What the files state about one thing.
    Thing,
    /// The things of a class.
    List,
}

impl ThingRole {
    /// The role of `page`, if it has one.
    pub(super) async fn of(
        view: &RevisionView,
        page: &NamedNode,
    ) -> Result<Option<Self>> {
        Ok(if view.has_type(page, "ThingPage").await? {
            Some(Self::Thing)
        } else if view.has_type(page, "ThingClassPage").await? {
            Some(Self::List)
        } else {
            None
        })
    }
}

impl Catalog {
    /// Record how a link of `page` was decided. The links of the pages of
    /// things repeat statements of files that the website publishes as RDF,
    /// and there are many of them: only those that need attention have a
    /// record.
    pub(crate) fn record_reference(
        &self,
        page: &Page,
        original: &str,
        classification: &Classification,
    ) -> Result<()> {
        if page.thing_role.is_some() && classification.kind.only_leads_on() {
            return Ok(());
        }
        self.recorder.record(&page.source, original, classification)
    }
}
