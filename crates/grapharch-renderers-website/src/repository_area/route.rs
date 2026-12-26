//! The addresses of the Repository chapter, as the website placed them.
use {
    crate::catalog::Catalog,
    anyhow::Result,
    grapharch_core::{placed_address::PlacedAddress, repository::topic::Topic},
    grapharch_render_engine::model::Plan,
    std::collections::BTreeMap,
};

/// The address of every page of the chapter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RepositoryRoute {
    // bounded: one for each of the eight topics.
    pages: BTreeMap<Topic, PlacedAddress>,
}

impl RepositoryRoute {
    /// The recorded addresses. A target that is planned from a stored graph
    /// may have none, because no build placed its pages: its chapter is then
    /// at the usual addresses.
    pub(crate) async fn read(plan: &Plan) -> Result<Self> {
        let mut pages = BTreeMap::new(); // bounded: eight topics.
        for topic in Topic::EVERY {
            let subject = topic.report(&plan.target);
            let address = PlacedAddress::read(&plan.source, &subject)
                .await?
                .unwrap_or_else(|| {
                    let usual = topic.usual_address();
                    PlacedAddress::new(usual.clone(), usual)
                });
            pages.insert(topic, address);
        }
        Ok(Self { pages })
    }

    /// The address of the overview.
    pub(crate) fn overview(&self) -> &str { self.topic(Topic::Overview) }

    /// The address of a topic's page.
    pub(crate) fn topic(&self, topic: Topic) -> &str {
        self.pages[&topic].published()
    }

    /// Whether a page of the chapter has the address `route`.
    pub(crate) fn has(&self, route: &str) -> bool {
        self.pages
            .values()
            .any(|page| page.published().eq_ignore_ascii_case(route))
    }

    /// Report the pages that are not at their usual address, each with the
    /// file that has that address.
    pub(super) fn report(&self, catalog: &Catalog, plan: &Plan) -> Result<()> {
        for (topic, address) in &self.pages {
            let title = match topic {
                Topic::Overview => catalog.chapters.repository_label(),
                topic => topic.title(),
            };
            catalog.report_move(title, address, &plan.target)?;
        }
        Ok(())
    }
}
