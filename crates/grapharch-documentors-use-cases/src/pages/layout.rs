//! How the things of a website are spread over the pages it has room for.
//! With room for all, each part of a thing has a page. With less, the parts
//! of some kinds share the page of their thing; with less still, the last
//! things of the largest kinds have none.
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

/// The things of one kind that have a page, of all there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) kind:   Kind,
    pub(super) things: usize,
    pub(super) of:     usize,
}

pub(super) struct Layout {
    /// The pages there is room for.
    pub(super) room: usize,
    // bounded: the kinds.
    together:        BTreeSet<Kind>,
    /// The kinds of which not every thing has a page.
    // bounded: the kinds.
    short: Vec<Shown>,
}

impl Layout {
    /// The kinds, the one whose pages matter most first.
    const ORDER: [Kind; 5] = [
        Kind::UseCase,
        Kind::Story,
        Kind::Persona,
        Kind::Outcome,
        Kind::DataElement,
    ];

    /// The layout of the things of all `sizes` on at most `room` pages. The
    /// kinds a reader opens least give way first.
    pub(super) fn new(sizes: &BTreeMap<Kind, Size>, room: usize) -> Self {
        let size = |kind| sizes.get(&kind).copied().unwrap_or_default();
        let mut pages: usize = sizes.values().map(|size| size.pages).sum();
        let mut together = BTreeSet::new(); // bounded: the kinds.
        for kind in Self::ORDER.into_iter().rev() {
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
            // By now every thing has at most one page. The use cases, which
            // hold everything together, come first. The other kinds share
            // what is left; what a small kind does not need is for the rest.
            let mut kinds = Self::ORDER;
            kinds.sort_by_key(|kind| {
                (*kind != Kind::UseCase, size(*kind).things)
            });
            let mut left = room;
            for (index, kind) in kinds.into_iter().enumerate() {
                let of = size(kind).things;
                let share = if kind == Kind::UseCase {
                    left
                } else {
                    left / (Self::ORDER.len() - index)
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
    pub(super) fn apart(&self, kind: Kind) -> bool {
        !self.together.contains(&kind)
    }

    pub(super) fn together(&self) -> impl Iterator<Item = Kind> + '_ {
        self.together.iter().copied()
    }

    pub(super) fn short(&self) -> &[Shown] { &self.short }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let layout = Layout::new(&sizes, room);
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
        assert_eq!(Layout::new(&sizes, 159).short(), [Shown {
            kind:   Kind::Story,
            things: 99,
            of:     100,
        }]);
        assert_eq!(Layout::new(&sizes, 30).short(), [
            Shown { kind: Kind::DataElement, things: 10, of: 50 },
            Shown { kind: Kind::Story, things: 10, of: 100 },
        ]);
    }
}
