//! Whether the parts of each kind of thing have pages of their own. A
//! website has room for a number of pages; a project with more things than
//! that shows the parts of some kinds together on one page for each thing.
use {
    super::kind::Kind,
    std::collections::{BTreeMap, BTreeSet},
};

/// How many things of a kind there are, and pages when each part has one.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Size {
    pub(super) things: usize,
    pub(super) pages:  usize,
}

pub(super) struct Layout {
    // bounded: the kinds.
    together: BTreeSet<Kind>,
}

impl Layout {
    /// The layout that keeps the pages of all `sizes` within `limit` if one
    /// does. The kinds a reader opens least give way first; use cases never.
    pub(super) fn new(sizes: &BTreeMap<Kind, Size>, limit: usize) -> Self {
        let mut pages: usize = sizes.values().map(|size| size.pages).sum();
        let mut together = BTreeSet::new(); // bounded: the kinds.
        for kind in
            [Kind::DataElement, Kind::Outcome, Kind::Persona, Kind::Story]
        {
            if pages <= limit {
                break;
            }
            let size = sizes.get(&kind).copied().unwrap_or_default();
            if size.pages > size.things {
                pages -= size.pages - size.things;
                together.insert(kind);
            }
        }
        Self { together }
    }

    /// Whether each part of a thing of `kind` has a page of its own.
    pub(super) fn apart(&self, kind: Kind) -> bool {
        !self.together.contains(&kind)
    }

    pub(super) fn together(&self) -> impl Iterator<Item = Kind> + '_ {
        self.together.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_share_a_page_only_when_the_website_has_no_room() {
        let sizes = BTreeMap::from([
            (Kind::UseCase, Size { things: 10, pages: 60 }),
            (Kind::Story, Size { things: 100, pages: 900 }),
            (Kind::DataElement, Size {
                things: 50,
                pages:  200,
            }),
        ]);
        let together =
            |limit| Layout::new(&sizes, limit).together().collect::<Vec<_>>();
        assert_eq!(together(1160), []);
        assert_eq!(together(1159), [Kind::DataElement]);
        assert_eq!(together(1009), [Kind::Story, Kind::DataElement]);
        // Use cases keep theirs, whatever the limit.
        assert_eq!(together(1), [Kind::Story, Kind::DataElement]);
    }
}
