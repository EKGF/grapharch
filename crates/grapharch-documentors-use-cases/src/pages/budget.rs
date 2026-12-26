//! The links that lists of a website have together, when they repeat what
//! other pages say.
//!
//! No single page needs this: one that is too long ends early. It is for
//! the website, where each of 4,096 use cases may have such lists. Their
//! Markdown would leave the pages after them only a few lines, and their
//! links are most of what `references.nq` has room for.
use grapharch_core::family_limits::LINK_INDEX_ENTRIES;

/// Links of the lists of what is beneath each use case.
pub(super) const BENEATH: usize = LINK_INDEX_ENTRIES / 4;
/// Links to the use cases above each one whose profiles it inherits.
pub(super) const INHERITED: usize = LINK_INDEX_ENTRIES / 8;
/// Links to what does not meet the checks of each use case.
pub(super) const MISSING: usize = LINK_INDEX_ENTRIES / 8;

/// The most links one list may have, so that lists with these `needs` have
/// `links` together: short ones are complete before a long one gets more.
pub(super) fn share(
    links: usize,
    needs: impl IntoIterator<Item = usize>,
) -> usize {
    let mut needs: Vec<usize> =
        needs.into_iter().filter(|need| *need > 0).collect(); // bounded: the lists.
    needs.sort_unstable();
    let mut left = links;
    for (index, need) in needs.iter().enumerate() {
        let share = left / (needs.len() - index);
        if *need > share {
            return share;
        }
        left -= need;
    }
    usize::MAX
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn short_lists_are_complete_before_a_long_one_gets_more() {
        assert_eq!(share(60, [20, 40]), usize::MAX);
        assert_eq!(share(160, [40, 0, 400, 20]), 100);
        assert_eq!(share(100, [400, 400]), 50);
        assert_eq!(share(1, [2, 2]), 0);
        assert_eq!(share(0, []), usize::MAX);
    }
}
