//! Which classes keep the pages of their things when a website has no room
//! for all of them.

/// Decide for each class, given the number of pages it needs, whether it has
/// them. The classes with the most give way first: that leaves the most
/// classes complete.
pub(crate) fn kept(pages: &[usize], room: usize) -> Vec<bool> {
    let mut kept = vec![true; pages.len()];
    let mut wanted: usize = pages.iter().sum();
    // bounded: the classes.
    let mut largest: Vec<usize> = (0..pages.len()).collect();
    largest.sort_by_key(|class| std::cmp::Reverse(pages[*class]));
    for class in largest {
        if wanted <= room {
            break;
        }
        kept[class] = false;
        wanted -= pages[class];
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::kept;

    #[test]
    fn the_largest_classes_give_way() {
        assert_eq!(kept(&[3, 50, 4], 57), [true; 3]);
        assert_eq!(kept(&[3, 50, 4], 56), [true, false, true]);
        assert_eq!(kept(&[3, 50, 4], 6), [true, false, false]);
        assert_eq!(kept(&[3, 50, 4], 0), [false; 3]);
        assert!(kept(&[], 0).is_empty());
    }
}
