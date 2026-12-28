//! How the things of a website are spread over the pages it has room for.
//! With room for all, each part of a thing has a page. With less, the parts
//! of some kinds share the page of their thing; with less still, the last
//! things of the largest kinds have none.
use std::collections::{BTreeMap, BTreeSet};

/// How many things of a kind there are, and pages when each part has one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Size {
    /// How many things there are.
    pub things: usize,
    /// Their pages when each part has one.
    pub pages:  usize,
}

/// The things of one kind that have a page, of all there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown<K> {
    /// The kind of the things.
    pub kind:   K,
    /// How many of them have a page.
    pub things: usize,
    /// How many there are.
    pub of:     usize,
}

/// Which parts and which things of each kind have a page.
pub struct Layout<K> {
    /// The pages there is room for.
    pub room: usize,
    // bounded: the kinds.
    together: BTreeSet<K>,
    /// The kinds of which not every thing has a page.
    // bounded: the kinds.
    short: Vec<Shown<K>>,
}

impl<K: Copy + Ord> Layout<K> {
    /// The layout of the things of all `sizes` on at most `room` pages.
    /// `kinds` has the one whose pages matter most first, and those that a
    /// reader opens least, which give way first, last.
    pub fn new(kinds: &[K], sizes: &BTreeMap<K, Size>, room: usize) -> Self {
        let size = |kind: K| sizes.get(&kind).copied().unwrap_or_default();
        let mut pages: usize = sizes.values().map(|size| size.pages).sum();
        let mut together = BTreeSet::new(); // bounded: the kinds.
        for kind in kinds.iter().copied().rev() {
            if pages <= room {
                break;
            }
            let size = size(kind);
            if size.pages > size.things {
                pages -= size.pages - size.things;
                together.insert(kind);
            }
        }
        let mut short = Vec::new(); // bounded: the kinds.
        if pages > room {
            // By now every thing has at most one page. The first kind, which
            // holds everything together, comes first. The other kinds share
            // what is left; what a small kind does not need is for the rest.
            let first = kinds.first().copied();
            let mut kinds = kinds.to_vec(); // bounded: the kinds.
            kinds
                .sort_by_key(|kind| (Some(*kind) != first, size(*kind).things));
            let count = kinds.len();
            let mut left = room;
            for (index, kind) in kinds.into_iter().enumerate() {
                let of = size(kind).things;
                let share = if Some(kind) == first {
                    left
                } else {
                    left / (count - index)
                };
                let things = of.min(share);
                left -= things;
                if things < of {
                    short.push(Shown { kind, things, of });
                }
            }
        }
        Self { room, together, short }
    }

    /// Whether each part of a thing of `kind` has a page of its own.
    pub fn apart(&self, kind: K) -> bool { !self.together.contains(&kind) }

    /// The kinds of which each thing has all its parts on one page.
    pub fn together(&self) -> impl Iterator<Item = K> + '_ {
        self.together.iter().copied()
    }

    /// The kinds of which not every thing has a page.
    pub fn short(&self) -> &[Shown<K>] { &self.short }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum Kind {
        UseCase,
        Story,
        Outcome,
        Persona,
        DataElement,
    }

    const KINDS: [Kind; 5] = [
        Kind::UseCase,
        Kind::Story,
        Kind::Persona,
        Kind::Outcome,
        Kind::DataElement,
    ];

    fn sizes() -> BTreeMap<Kind, Size> {
        BTreeMap::from([
            (Kind::UseCase, Size { things: 10, pages: 60 }),
            (Kind::Story, Size { things: 100, pages: 900 }),
            (Kind::DataElement, Size {
                things: 50,
                pages:  200,
            }),
        ])
    }

    #[test]
    fn parts_share_a_page_only_when_the_website_has_no_room() {
        let sizes = sizes();
        let together = |room| {
            let layout = Layout::new(&KINDS, &sizes, room);
            assert!(layout.short().is_empty(), "{room}");
            layout.together().collect::<Vec<_>>()
        };
        assert_eq!(together(1160), []);
        assert_eq!(together(1159), [Kind::DataElement]);
        assert_eq!(together(1009), [Kind::Story, Kind::DataElement]);
        assert_eq!(together(209), [
            Kind::UseCase,
            Kind::Story,
            Kind::DataElement
        ]);
        assert_eq!(together(160).len(), 3);
    }

    #[test]
    fn the_last_things_have_no_page_when_one_each_is_too_many() {
        let sizes = sizes();
        // The many stories give way, not the few data elements.
        assert_eq!(Layout::new(&KINDS, &sizes, 159).short(), [
            Shown { kind: Kind::Story, things: 99, of: 100 }
        ]);
        assert_eq!(Layout::new(&KINDS, &sizes, 30).short(), [
            Shown { kind: Kind::DataElement, things: 10, of: 50 },
            Shown { kind: Kind::Story, things: 10, of: 100 },
        ]);
    }
}
