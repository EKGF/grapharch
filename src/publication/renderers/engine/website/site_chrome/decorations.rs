//! Decorations a profile or a theme of its lineage declares for the content
//! column, such as the thin rule along its right edge on the EKGF sites
//! (`ga:contentEdgeRule`). The most specific declaration applies.
use {
    super::{ChromeSources, flag::Flag},
    crate::publication::renderers::engine::model::Plan,
    anyhow::Result,
};

const CONTENT_EDGE_RULE: Flag<'static> = Flag::new("contentEdgeRule", false);

#[derive(Clone, Copy, Default)]
pub(in crate::publication::renderers::engine::website) struct Decorations {
    content_edge_rule: bool,
}

impl Decorations {
    pub async fn read(plan: &Plan, sources: &ChromeSources) -> Result<Self> {
        let content_edge_rule =
            match sources.nearest(plan, "contentEdgeRule").await? {
                Some(subject) => CONTENT_EDGE_RULE.read(plan, subject).await?,
                None => false,
            };
        Ok(Self { content_edge_rule })
    }

    /// The body attributes that switch the decorations on.
    pub fn body_attributes(self) -> &'static str {
        if self.content_edge_rule {
            " data-content-edge-rule"
        } else {
            ""
        }
    }
}
