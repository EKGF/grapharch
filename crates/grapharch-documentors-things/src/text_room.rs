//! How much Markdown each thing may take, so that a website holds all of
//! them.
use grapharch_core::{
    limits::FRAGMENT_BYTES,
    publication_capacity::PublicationCapacity,
};

/// The least Markdown that a thing has room for.
pub(crate) const LEAST: usize = 2048;

/// The Markdown that the things of a website have room for.
pub(crate) struct TextRoom {
    /// What all of them may take: the other pages need the rest.
    all:              usize,
    pub(crate) taken: usize,
    /// The things that still need room.
    pub(crate) pages: usize,
}

impl TextRoom {
    pub(crate) fn new(capacity: PublicationCapacity, pages: usize) -> Self {
        Self {
            all: capacity.content_bytes / 4 * 3,
            taken: 0,
            pages,
        }
    }

    /// The room of the next thing: as much as any subject has until half is
    /// taken, and then an equal share of what is left.
    pub(crate) fn next(&self) -> usize {
        let left = self.all.saturating_sub(self.taken);
        if left > self.all / 2 {
            return FRAGMENT_BYTES;
        }
        (left / self.pages.max(1)).clamp(LEAST, FRAGMENT_BYTES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_things_share_what_is_left() {
        let capacity = PublicationCapacity {
            content_bytes: 4 * 1024 * 1024,
            ..PublicationCapacity::default()
        };
        let mut room = TextRoom::new(capacity, 100);
        assert_eq!(room.next(), FRAGMENT_BYTES);
        room.taken = 2 * 1024 * 1024;
        room.pages = 64;
        assert_eq!(room.next(), 16 * 1024);
        room.taken = 3 * 1024 * 1024;
        assert_eq!(room.next(), LEAST);
    }
}
