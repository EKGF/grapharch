//! Places in a tree from the top down, also when it is no tree.
use std::collections::BTreeSet;

/// The groups of places that are above one another, each after every group
/// above it. A place outside a cycle is a group of its own.
///
/// `above` has the places directly above each one. Each is visited once, and
/// none by recursion, however deep it is.
pub(super) fn from_the_top(above: &[BTreeSet<usize>]) -> Vec<Vec<usize>> {
    let mut climb = Climb {
        reached: vec![None; above.len()],
        ..Climb::default()
    };
    for start in 0..above.len() {
        if climb.reached[start].is_none() {
            climb.from(start, above);
        }
    }
    climb.groups
}

/// Tarjan's algorithm for strongly connected components, with its own stack.
#[derive(Default)]
struct Climb {
    /// When each place was reached, and the first place known to be above it
    /// that is not in a group yet.
    // bounded: the places.
    reached: Vec<Option<(usize, usize)>>,
    // bounded: the places.
    grouped: BTreeSet<usize>,
    /// The places that are in no group yet.
    // bounded: the places.
    open: Vec<usize>,
    count:   usize,
    // bounded: the places.
    groups:  Vec<Vec<usize>>,
}

impl Climb {
    fn from(&mut self, start: usize, above: &[BTreeSet<usize>]) {
        self.reach(start);
        let mut path = vec![(start, above[start].iter())]; // bounded: the places.
        while let Some((place, others)) = path.last_mut() {
            let place = *place;
            if let Some(other) = others.next() {
                match self.reached[*other] {
                    None => {
                        self.reach(*other);
                        path.push((*other, above[*other].iter()));
                    },
                    Some((at, _)) if !self.grouped.contains(other) => {
                        self.lower(place, at);
                    },
                    Some(_) => {},
                }
                continue;
            }
            path.pop();
            let Some((at, first)) = self.reached[place] else {
                continue
            };
            if let Some((beneath, _)) = path.last() {
                self.lower(*beneath, first);
            }
            if at == first {
                self.close(place);
            }
        }
    }

    fn reach(&mut self, place: usize) {
        self.reached[place] = Some((self.count, self.count));
        self.count += 1;
        self.open.push(place);
    }

    fn lower(&mut self, place: usize, to: usize) {
        if let Some((_, first)) = &mut self.reached[place] {
            *first = to.min(*first);
        }
    }

    /// Make a group of `place` and all that were reached from it.
    fn close(&mut self, place: usize) {
        let from = self
            .open
            .iter()
            .rposition(|open| *open == place)
            .unwrap_or_default();
        let group = self.open.split_off(from);
        self.grouped.extend(&group);
        self.groups.push(group);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups(above: &[&[usize]]) -> Vec<Vec<usize>> {
        let above: Vec<BTreeSet<usize>> = above
            .iter()
            .map(|above| above.iter().copied().collect())
            .collect();
        let mut groups = from_the_top(&above);
        for group in &mut groups {
            group.sort_unstable();
        }
        groups
    }

    #[test]
    fn what_is_above_comes_first() {
        assert_eq!(groups(&[&[1], &[2], &[]]), [[2], [1], [0]]);
        // Two parents that share theirs.
        assert_eq!(groups(&[&[1, 2], &[3], &[3], &[]]), [
            [3],
            [1],
            [2],
            [0]
        ]);
        assert!(groups(&[]).is_empty());
    }

    #[test]
    fn a_cycle_is_one_group() {
        assert_eq!(groups(&[&[0]]), [[0]]);
        assert_eq!(groups(&[&[1], &[2, 4], &[3], &[1], &[]]), [
            vec![4],
            vec![1, 2, 3],
            vec![0]
        ]);
    }

    #[test]
    fn a_deep_tree_needs_no_deep_stack() {
        let above: Vec<BTreeSet<usize>> = (0..200_000_usize)
            .map(|n| n.checked_sub(1).into_iter().collect())
            .collect();
        assert_eq!(from_the_top(&above).len(), 200_000);
    }
}
