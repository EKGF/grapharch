//! What the use cases have, in the order of their tree: how many different
//! things any part of it has, and which, without reading that part.
use {
    super::order::Order,
    oxrdf::NamedNode,
    std::{collections::BTreeMap, ops::Range},
};

/// The things of one kind, in the order of the tree.
#[derive(Default)]
pub(super) struct List<'a> {
    /// Use cases and what each has.
    // bounded: the facts of the use cases.
    pub(super) pairs: Vec<(&'a NamedNode, &'a NamedNode)>,
    /// Where each thing is in `pairs`, in order.
    // bounded: `pairs`.
    places: BTreeMap<&'a NamedNode, Vec<usize>>,
    /// A tree of the least place before each pair that has the same thing,
    /// counted from 1; 0 is none. The leaves are the last half.
    // bounded: four numbers for each pair.
    before: Vec<usize>,
    /// Where the pairs of each use case start, and the last ones end.
    // bounded: the use cases, and one.
    starts: Vec<usize>,
}

impl<'a> List<'a> {
    /// What each use case has, as `things` says.
    pub(super) fn of<T: IntoIterator<Item = &'a NamedNode>>(
        order: &Order<'a>,
        things: impl Fn(&'a NamedNode) -> T,
    ) -> Self {
        let mut list = Self::default();
        for case in order.cases() {
            list.starts.push(list.pairs.len());
            list.pairs
                .extend(things(case).into_iter().map(|thing| (*case, thing)));
        }
        list.starts.push(list.pairs.len());
        list.index();
        list
    }

    /// The list of `pairs` alone, without a tree.
    #[cfg(test)]
    pub(super) fn from_pairs(
        pairs: impl IntoIterator<Item = (&'a NamedNode, &'a NamedNode)>,
    ) -> Self {
        let pairs = pairs.into_iter().collect(); // bounded: a test.
        let mut list = Self { pairs, ..Self::default() };
        list.index();
        list
    }

    /// Where the pairs of a part of the tree are.
    pub(super) fn range(&self, part: &Range<usize>) -> Range<usize> {
        self.starts[part.start]..self.starts[part.end]
    }

    /// How many different things each use case has with those beneath it, in
    /// the order of the tree.
    pub(super) fn totals(&self, order: &Order<'_>) -> Vec<usize> {
        let ranges: Vec<Range<usize>> =
            order.parts().map(|part| self.range(&part)).collect(); // bounded: the use cases.
        self.different(&ranges)
    }

    /// The first `most` different things in a part of the tree.
    pub(super) fn first(
        &self,
        part: &Range<usize>,
        most: usize,
    ) -> Vec<&'a NamedNode> {
        let range = self.range(part);
        let mut found = Vec::new(); // bounded: `most`.
        let mut from = range.start;
        while found.len() < most &&
            let Some(place) = self
                .next(from, range.start)
                .filter(|place| *place < range.end)
        {
            found.push(self.pairs[place].1);
            from = place + 1;
        }
        found
    }

    /// Find the places, when all pairs are there.
    fn index(&mut self) {
        let leaves = self.pairs.len().next_power_of_two();
        self.before = vec![usize::MAX; 2 * leaves]; // bounded: `pairs`.
        for (at, (_, thing)) in self.pairs.iter().enumerate() {
            let places = self.places.entry(thing).or_default();
            self.before[leaves + at] =
                places.last().map_or(0, |place| place + 1);
            places.push(at);
        }
        for node in (1..leaves).rev() {
            self.before[node] =
                self.before[2 * node].min(self.before[2 * node + 1]);
        }
    }

    /// The first place from `from` on whose thing is not earlier in the part
    /// of the list that starts at `start`.
    pub(super) fn next(&self, from: usize, start: usize) -> Option<usize> {
        let leaves = self.before.len() / 2;
        let mut node = leaves + from;
        if from >= leaves {
            return None;
        }
        // Up to the first tree on the right that has one, then down in it.
        while self.before[node] > start {
            while node % 2 == 1 {
                node /= 2;
                if node <= 1 {
                    return None;
                }
            }
            node += 1;
        }
        while node < leaves {
            node *= 2;
            if self.before[node] > start {
                node += 1;
            }
        }
        Some(node - leaves)
    }

    /// The use cases in `part` that have `thing`.
    pub(super) fn owners(
        &self,
        thing: &NamedNode,
        part: &Range<usize>,
    ) -> &[usize] {
        let places = self.places.get(thing).map_or(&[][..], Vec::as_slice);
        let first = places.partition_point(|place| *place < part.start);
        let last = places.partition_point(|place| *place < part.end);
        &places[first..last]
    }

    /// How many different things each of `parts` has.
    pub(super) fn different(&self, parts: &[Range<usize>]) -> Vec<usize> {
        let mut ends: Vec<usize> = (0..parts.len()).collect(); // bounded: `parts`.
        ends.sort_unstable_by_key(|part| parts[*part].end);
        let mut counted = vec![0; parts.len()]; // bounded: `parts`.
        let mut last = Lasts::new(self.pairs.len());
        let leaves = self.before.len() / 2;
        let mut read = 0;
        for part in ends {
            while read < parts[part].end {
                if let Some(earlier) = self.before[leaves + read].checked_sub(1)
                {
                    last.remove(earlier);
                }
                last.add(read);
                read += 1;
            }
            counted[part] =
                last.until(parts[part].end) - last.until(parts[part].start);
        }
        counted
    }
}

/// Counts the places where a thing was last seen, up to any place.
struct Lasts {
    // bounded: one number for each pair.
    sums: Vec<usize>,
}

impl Lasts {
    fn new(places: usize) -> Self {
        Self { sums: vec![0; places + 1] } // bounded: one number for each pair.
    }

    fn add(&mut self, place: usize) {
        let mut at = place + 1;
        while at < self.sums.len() {
            self.sums[at] += 1;
            at += at.isolate_lowest_one();
        }
    }

    fn remove(&mut self, place: usize) {
        let mut at = place + 1;
        while at < self.sums.len() {
            self.sums[at] -= 1;
            at += at.isolate_lowest_one();
        }
    }

    /// How many are before `place`.
    fn until(&self, place: usize) -> usize {
        let mut at = place;
        let mut sum = 0;
        while at > 0 {
            sum += self.sums[at];
            at &= at - 1;
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iri(name: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("urn:example:{name}"))
    }

    #[test]
    fn a_part_of_a_list_has_each_thing_once() {
        let owner = iri("case");
        let things = ["a", "b", "a", "c", "b", "a", "d"].map(iri);
        let list = List::from_pairs(things.iter().map(|thing| (&owner, thing)));
        // bounded: a test.
        let mut parts = Vec::new();
        for start in 0..=things.len() {
            parts.extend((start..=things.len()).map(|end| start..end));
        }
        let counted = list.different(&parts);
        for (part, counted) in parts.iter().zip(counted) {
            let mut seen: Vec<&NamedNode> = Vec::new();
            for thing in &things[part.clone()] {
                if !seen.contains(&thing) {
                    seen.push(thing);
                }
            }
            assert_eq!(counted, seen.len(), "{part:?}");
            let mut found = Vec::new();
            let mut from = part.start;
            while let Some(place) = list
                .next(from, part.start)
                .filter(|place| *place < part.end)
            {
                found.push(&things[place]);
                from = place + 1;
            }
            assert_eq!(found, seen, "{part:?}");
        }
        assert_eq!(list.owners(&things[0], &(1..6)), [2, 5]);
        assert!(List::default().different(&[]).is_empty());
    }
}
