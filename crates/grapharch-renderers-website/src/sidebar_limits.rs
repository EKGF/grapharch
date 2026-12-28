//! How much of a page tree a sidebar shows. Every page repeats its sidebar,
//! so without limits the size of a website grows with the square of its
//! number of pages.

/// Most pages whose whole tree every page shows. A larger tree opens only
/// around the current page; its other branches are links to their own pages.
pub(crate) const MAX_WHOLE_TREE: usize = 512;

/// Most items beneath one another whose whole list every page shows. Of a
/// longer one a page shows [`WINDOW`], and a link to the page that has all.
const MAX_LEVEL: usize = 256;
const WINDOW: usize = 100;
/// Items beneath one another whose pages show the same [`WINDOW`].
const STEP: usize = WINDOW / 2;

/// The items of one level that a page shows.
pub(crate) struct Level<'a, T> {
    pub shown: &'a [T],
    /// The number of items, when the page shows only some of them.
    pub cut:   Option<usize>,
}

impl<'a, T> Level<'a, T> {
    /// All items of a level, or those around the first that `is_current`.
    pub(crate) fn around(
        all: &'a [T],
        is_current: impl FnMut(&T) -> bool,
    ) -> Self {
        if all.len() <= MAX_LEVEL {
            return Self { shown: all, cut: None }
        }
        let current = all.iter().position(is_current).unwrap_or(0);
        // The pages of one step show the same items, so they share a menu.
        let start = (current / STEP * STEP)
            .saturating_sub(STEP / 2)
            .min(all.len() - WINDOW);
        Self {
            shown: &all[start..start + WINDOW],
            cut:   Some(all.len()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_level_shows_the_items_around_the_current_one() {
        let items: Vec<usize> = (0..MAX_LEVEL + 1).collect();
        let level = Level::around(&items[..MAX_LEVEL], |_| false);
        assert_eq!((level.shown.len(), level.cut), (MAX_LEVEL, None));
        for (current, first) in
            [(0, 0), (99, 25), (100, 75), (149, 75), (256, 157)]
        {
            let level = Level::around(&items, |item| *item == current);
            assert_eq!(level.cut, Some(items.len()));
            assert_eq!(level.shown.len(), WINDOW);
            assert_eq!(level.shown[0], first);
            assert!(level.shown.contains(&current));
        }
        assert_eq!(Level::around(&items, |_| false).shown[0], 0);
    }
}
