//! The links of a website that no page has written: those of its header,
//! footer and navigation, which its definitions state once for every page.
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, PoisonError},
};

/// One such link to the website itself.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct StatedLink {
    /// Relative to the root of the website.
    pub(super) target: String,
    /// What the link is, such as a header link.
    pub(super) kind:   &'static str,
}

/// The links stated so far. A clone shares them.
#[derive(Clone, Debug, Default)]
pub(super) struct StatedLinks(
    // bounded: the capped links of one header, footer and navigation.
    Arc<Mutex<BTreeSet<StatedLink>>>,
);

impl StatedLinks {
    pub(super) fn add(&self, link: StatedLink) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(link);
    }

    // bounded: as the type.
    pub(super) fn all(&self) -> Vec<StatedLink> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }
}
