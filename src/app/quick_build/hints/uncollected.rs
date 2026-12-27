//! What a file of hints defines for a specification only.
//!
//! A project can define its website and a specification in one file. The
//! components of the specification show fragments that its collectors
//! contribute. The website does not run those, so in its graph the
//! components would refer to fragments that do not exist.
use {
    super::merge::Merged,
    anyhow::Result,
    grapharch_core::{namespace::term, view::RevisionView},
    oxrdf::{NamedNode, Term},
    std::{collections::BTreeSet, sync::Arc},
};

/// The components that show a fragment of a collector that the website does
/// not run, and their placements.
pub(super) struct Uncollected(
    // bounded: resources of the budgeted definitions files.
    Arc<BTreeSet<NamedNode>>,
);

impl Uncollected {
    /// Those in `view`, whose website runs the collectors that `merged`
    /// states.
    pub(super) async fn of(
        view: &RevisionView,
        merged: &Merged,
    ) -> Result<Self> {
        let mut found = BTreeSet::new();
        for used in ["CollectorUse", "DocumentorUse"] {
            let mut rows = view
                .dataset()
                .select(format!(
                    "SELECT DISTINCT ?use ?component ?placement WHERE {{ {} \
                     {} {} {} OPTIONAL {{ {} }} }}",
                    view.pattern(&format!("?use a {}", term(used)), 0),
                    view.pattern(
                        &format!("?use {} ?fragment", term("fragment")),
                        1
                    ),
                    view.pattern(
                        &format!("?component {} ?fragment", term("fragment")),
                        2
                    ),
                    view.pattern(
                        &format!("?component a {}", term("Component")),
                        3
                    ),
                    view.pattern(
                        &format!("?placement {} ?component", term("component")),
                        4
                    ),
                ))
                .await?;
            while let Some(row) = rows.next().await? {
                if merged.has(&term("collector"), &row["use"]) {
                    continue;
                }
                for name in ["component", "placement"] {
                    if let Some(Term::NamedNode(node)) = row.get(name) {
                        found.insert(node.clone());
                    }
                }
            }
        }
        Ok(Self(Arc::new(found)))
    }

    pub(super) fn is_empty(&self) -> bool { self.0.is_empty() }

    pub(super) fn contains(&self, value: &Term) -> bool {
        matches!(value, Term::NamedNode(node) if self.0.contains(node))
    }

    pub(super) fn resources(&self) -> Arc<BTreeSet<NamedNode>> {
        self.0.clone()
    }
}
