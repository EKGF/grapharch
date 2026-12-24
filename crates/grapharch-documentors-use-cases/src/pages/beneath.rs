//! What the use cases beneath a use case have, read once from the tree: the
//! things of a use case and of all beneath it are next to each other.
use {
    super::{contents::Contents, kind::Kind, model::Model},
    grapharch_core::family_limits::LINK_INDEX_ENTRIES,
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        ops::Range,
    },
};

/// The kinds of thing that a use case shows of those beneath it.
const KINDS: [Kind; 4] =
    [Kind::Story, Kind::Outcome, Kind::Persona, Kind::DataElement];
/// Things that one page lists, so that no tree makes pages slow.
const MOST: usize = 500;
/// Use cases that one row names before it counts the others.
const NAMED: usize = super::site::MAX_NAMED;
/// Links that all these lists of a website have together: they repeat what
/// other pages say, which need the rest.
const LINKS: usize = LINK_INDEX_ENTRIES / 4;

/// One thing of the use cases beneath another.
pub(super) struct Row<'a> {
    pub(super) thing:  &'a NamedNode,
    /// The first of the use cases that have it, in the order of the tree.
    // bounded: NAMED.
    pub(super) owners: Vec<&'a NamedNode>,
    /// How many others have it.
    pub(super) others: usize,
}

/// What one use case shows of those beneath it.
#[derive(Default)]
pub(super) struct Found<'a> {
    /// Each thing that the use case does not have itself.
    // bounded: MOST.
    pub(super) rows: Vec<Row<'a>>,
    /// How many others there are.
    pub(super) more: usize,
}

/// The things of one kind, in the order of the tree.
#[derive(Default)]
struct List<'a> {
    /// Use cases and what each has.
    // bounded: the facts of the use cases.
    pairs: Vec<(&'a NamedNode, &'a NamedNode)>,
    /// Where each thing is in `pairs`, in order.
    // bounded: `pairs`.
    places: BTreeMap<&'a NamedNode, Vec<usize>>,
    /// A tree of the least place before each pair that has the same thing,
    /// counted from 1; 0 is none. The leaves are the last half.
    // bounded: four numbers for each pair.
    before: Vec<usize>,
}

impl<'a> List<'a> {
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
    fn next(&self, from: usize, start: usize) -> Option<usize> {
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
    fn owners(&self, thing: &NamedNode, part: &Range<usize>) -> &[usize] {
        let places = self.places.get(thing).map_or(&[][..], Vec::as_slice);
        let first = places.partition_point(|place| *place < part.start);
        let last = places.partition_point(|place| *place < part.end);
        &places[first..last]
    }

    /// How many different things each of `parts` has.
    fn different(&self, parts: &[Range<usize>]) -> Vec<usize> {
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

/// What is beneath one use case, of one kind.
#[derive(Clone, Default)]
struct Part {
    /// Where the pairs of the use cases beneath it are.
    range:  Range<usize>,
    /// The different things there that the use case does not have itself.
    things: usize,
}

#[derive(Default)]
pub(super) struct Beneath<'a> {
    lists: [List<'a>; KINDS.len()],
    // bounded: the use cases.
    parts: BTreeMap<&'a NamedNode, [Part; KINDS.len()]>,
    /// Links that one list may have.
    share: usize,
}

impl<'a> Beneath<'a> {
    pub(super) fn new(
        model: &'a Model,
        contents: &'a BTreeMap<NamedNode, Contents>,
    ) -> Self {
        Self::within(model, contents, LINKS)
    }

    fn within(
        model: &'a Model,
        contents: &'a BTreeMap<NamedNode, Contents>,
        links: usize,
    ) -> Self {
        let mut beneath = Self::default();
        // bounded: the use cases.
        let mut places: Vec<(&NamedNode, [Range<usize>; KINDS.len()])> =
            Vec::new();
        // Use cases to visit; those with starts are to be closed.
        // bounded: the use cases.
        let mut open: Vec<(&NamedNode, Option<[usize; KINDS.len()]>)> =
            model.roots.iter().rev().map(|root| (root, None)).collect(); // bounded: the use cases at the top.
        while let Some((iri, starts)) = open.pop() {
            if let Some(starts) = starts {
                let ends = beneath.ends();
                places.push((
                    iri,
                    std::array::from_fn(|kind| starts[kind]..ends[kind]),
                ));
                continue;
            }
            let Some(case) = model.cases.get(iri) else {
                continue
            };
            for (kind, list) in KINDS.iter().zip(&mut beneath.lists) {
                list.pairs.extend(
                    contents[iri]
                        .things(case, *kind)
                        .into_iter()
                        .map(|thing| (iri, thing)),
                );
            }
            open.push((iri, Some(beneath.ends())));
            open.extend(case.children.iter().rev().map(|child| (child, None)));
        }
        for (kind, list) in beneath.lists.iter_mut().enumerate() {
            list.index();
            let ranges: Vec<Range<usize>> = places
                .iter()
                .map(|(_, ranges)| ranges[kind].clone())
                .collect(); // bounded: the use cases.
            let counted = list.different(&ranges);
            for (((iri, _), range), different) in
                places.iter().zip(ranges).zip(counted)
            {
                // What the use case has itself is on its page already.
                let own = contents[*iri]
                    .things(&model.cases[*iri], KINDS[kind])
                    .into_iter()
                    .filter(|thing| !list.owners(thing, &range).is_empty())
                    .count();
                beneath.parts.entry(iri).or_default()[kind] =
                    Part { range, things: different - own };
            }
        }
        beneath.share = beneath.fair(links);
        beneath
    }

    fn ends(&self) -> [usize; KINDS.len()] {
        self.lists.each_ref().map(|list| list.pairs.len())
    }

    /// The most links one list may have, so that all have `links` at most:
    /// short lists are complete before a long one gets more.
    fn fair(&self, links: usize) -> usize {
        // Each row links its thing and the use cases that have it, and that
        // of a story its personas: never more than there are of each.
        let mut needs: Vec<usize> = self
            .parts
            .values()
            .flat_map(|parts| {
                let rows = parts.each_ref().map(|part| part.things.min(MOST));
                parts.each_ref().into_iter().enumerate().map(
                    move |(kind, part)| {
                        let owners = part.range.len().min(rows[kind] * NAMED);
                        let personas = if KINDS[kind] == Kind::Story {
                            rows[kind] * NAMED
                        } else {
                            0
                        };
                        rows[kind] + owners + personas
                    },
                )
            })
            .filter(|need| *need > 0)
            .collect(); // bounded: one for each use case and kind.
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

    fn part(&self, case: &NamedNode, kind: Kind) -> Option<(usize, &Part)> {
        let index = KINDS.iter().position(|known| *known == kind)?;
        Some((index, &self.parts.get(case)?[index]))
    }

    /// Whether use cases beneath `case` have a thing of `kind` that it does
    /// not have itself.
    pub(super) fn has(&self, case: &NamedNode, kind: Kind) -> bool {
        self.part(case, kind)
            .is_some_and(|(_, part)| part.things > 0)
    }

    /// The things of `kind` that use cases beneath `case` have, and `case`,
    /// which has `own`, does not. `linked` are the others that the row of a
    /// thing links.
    pub(super) fn of(
        &self,
        case: &NamedNode,
        kind: Kind,
        own: &BTreeSet<&NamedNode>,
        linked: impl Fn(&NamedNode) -> Vec<&'a NamedNode>,
    ) -> Found<'a> {
        let Some((index, part)) = self.part(case, kind) else {
            return Found::default();
        };
        let list = &self.lists[index];
        let mut rows = Vec::new(); // bounded: MOST.
        let mut links = 0;
        let mut others: BTreeSet<&NamedNode> = BTreeSet::new(); // bounded: `share`, and one row.
        let mut from = part.range.start;
        while rows.len() < part.things.min(MOST) &&
            let Some(place) = list
                .next(from, part.range.start)
                .filter(|place| *place < part.range.end)
        {
            from = place + 1;
            let thing = list.pairs[place].1;
            if own.contains(thing) {
                continue;
            }
            let places = list.owners(thing, &part.range);
            let owners: Vec<&NamedNode> = places
                .iter()
                .take(NAMED)
                .map(|place| list.pairs[*place].0)
                .collect(); // bounded: NAMED.
            links += 1;
            for other in owners.iter().copied().chain(linked(thing)) {
                links += usize::from(others.insert(other));
            }
            if links > self.share {
                break;
            }
            rows.push(Row {
                thing,
                others: places.len() - owners.len(),
                owners,
            });
        }
        Found { more: part.things - rows.len(), rows }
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
        let mut list = List {
            pairs: things.iter().map(|thing| (&owner, thing)).collect(),
            ..List::default()
        };
        list.index();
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

    #[test]
    fn what_a_list_has_no_room_for_is_counted() {
        let [case, one, two] = ["case", "one", "two"].map(iri);
        let things = ["a", "b", "a", "c", "own"].map(iri);
        let mut list = List {
            pairs: [&one, &one, &two, &two, &two]
                .into_iter()
                .zip(&things)
                .collect(),
            ..List::default()
        };
        list.index();
        let mut beneath = Beneath {
            parts: BTreeMap::from([(&case, {
                let mut parts: [Part; KINDS.len()] = Default::default();
                parts[1] = Part { range: 0..5, things: 3 };
                parts
            })]),
            ..Beneath::default()
        };
        beneath.lists[1] = list;
        let own = BTreeSet::from([&things[4]]);
        // Row a has three links and row b, of the same use case, one.
        for (share, listed) in [(0, 0), (2, 0), (3, 1), (4, 2), (5, 3)] {
            beneath.share = share;
            let found = beneath.of(&case, Kind::Outcome, &own, |_| Vec::new());
            assert_eq!(found.rows.len(), listed, "{share}");
            assert_eq!(found.more, 3 - listed, "{share}");
        }
        assert!(beneath.has(&case, Kind::Outcome));
        assert!(!beneath.has(&case, Kind::Story));
    }

    #[test]
    fn short_lists_are_complete_before_a_long_one_gets_more() {
        let share = |things: &[usize], links: usize| {
            let names: Vec<NamedNode> = (0..things.len())
                .map(|index| iri(&index.to_string()))
                .collect();
            let beneath = Beneath {
                parts: names
                    .iter()
                    .zip(things)
                    .map(|(name, things)| {
                        let mut parts: [Part; KINDS.len()] = Default::default();
                        // Each thing has one use case: two links.
                        parts[1] = Part { range: 0..*things, things: *things };
                        (name, parts)
                    })
                    .collect(),
                ..Beneath::default()
            };
            beneath.fair(links)
        };
        assert_eq!(share(&[10, 20], 60), usize::MAX);
        assert_eq!(share(&[10, 20, 200], 160), 100);
        assert_eq!(share(&[200, 200], 100), 50);
        assert_eq!(share(&[], 0), usize::MAX);
    }
}
