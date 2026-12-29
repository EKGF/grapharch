//! How much Markdown each thing may take, so that a website holds all of
//! them.
use grapharch_core::limits::FRAGMENT_BYTES;

/// The least Markdown that a thing with a page has room for.
pub(crate) const LEAST: usize = 2048;
/// The least that is left of it when the rest of the website turns out to be
/// larger than what was kept for it: a name, a type, and how many facts are
/// not shown.
pub(crate) const LAST: usize = 1024;

/// What the pages of files leave of the website.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    /// Bytes of Markdown.
    pub bytes:   usize,
    /// Fragments.
    pub entries: usize,
}

impl Room {
    /// What the things may take of it: the pages that come later need the
    /// rest.
    pub(crate) fn share(self) -> Self {
        Self {
            bytes:   self.bytes / 4 * 3,
            entries: self.entries / 4 * 3,
        }
    }
}

/// The Markdown that the things of a website have room for.
pub(crate) struct TextRoom {
    /// What all of them may take.
    all:              usize,
    pub(crate) taken: usize,
    /// The things that still need room.
    pub(crate) pages: usize,
}

impl TextRoom {
    /// The room of `pages` things that together may take `all` bytes.
    pub(crate) fn new(all: usize, pages: usize) -> Self {
        Self { all, taken: 0, pages }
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

    /// The most that each text may take, so that texts of `sizes` bytes take
    /// at most `all` together: small ones stay whole, and the others are
    /// equally long. `None` when `least` for each is too much.
    pub(crate) fn longest(
        mut sizes: Vec<usize>, // bounded: the things with a page.
        all: usize,
        least: usize,
    ) -> Option<usize> {
        sizes.sort_unstable();
        let mut left = all;
        for (shorter, size) in sizes.iter().enumerate() {
            let share = left / (sizes.len() - shorter);
            if *size > share {
                return (share >= least).then_some(share);
            }
            left -= size;
        }
        Some(FRAGMENT_BYTES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_things_share_what_is_left() {
        let mut room = TextRoom::new(3 * 1024 * 1024, 100);
        assert_eq!(room.next(), FRAGMENT_BYTES);
        room.taken = 2 * 1024 * 1024;
        room.pages = 64;
        assert_eq!(room.next(), 16 * 1024);
        room.taken = 3 * 1024 * 1024;
        assert_eq!(room.next(), LEAST);
    }

    #[test]
    fn only_the_longest_texts_become_shorter() {
        let longest =
            |sizes: &[usize], all| TextRoom::longest(sizes.to_vec(), all, 100);
        assert_eq!(longest(&[], 0), Some(FRAGMENT_BYTES));
        assert_eq!(longest(&[900, 50], 950), Some(FRAGMENT_BYTES));
        // The short one is whole, and the two others share the rest.
        assert_eq!(longest(&[900, 50, 700], 850), Some(400));
        assert_eq!(longest(&[900, 50, 700], 250), Some(100));
        assert_eq!(longest(&[900, 50, 700], 249), None);
        // Texts that need less than the least fit when their sum does.
        assert_eq!(longest(&[50, 60], 110), Some(FRAGMENT_BYTES));
        assert_eq!(longest(&[50, 60], 109), None);
    }
}
