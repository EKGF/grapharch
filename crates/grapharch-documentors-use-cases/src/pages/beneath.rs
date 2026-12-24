//! What the use cases beneath a use case have, read once from the tree: the
//! things of a use case and of all beneath it are next to each other.
use {
    super::{
        contents::Contents,
        kind::Kind,
        list::List,
        model::Model,
        order::Order,
    },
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
pub(super) const MOST: usize = 500;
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
    /// `needs` are the links of other lists that share what these have.
    pub(super) fn new(
        model: &'a Model,
        contents: &'a BTreeMap<NamedNode, Contents>,
        order: &Order<'a>,
        needs: impl IntoIterator<Item = usize>,
    ) -> Self {
        let mut beneath = Self {
            lists: KINDS.map(|kind| {
                List::of(order, |iri| {
                    contents[iri].things(&model.cases[iri], kind)
                })
            }),
            ..Self::default()
        };
        for (kind, list) in beneath.lists.iter().enumerate() {
            let ranges: Vec<Range<usize>> = order
                .parts()
                .map(|part| list.range(&(part.start + 1..part.end)))
                .collect(); // bounded: the use cases.
            let counted = list.different(&ranges);
            for ((iri, range), different) in
                order.cases().iter().zip(ranges).zip(counted)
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
        beneath.share = beneath.fair(LINKS, needs);
        beneath
    }

    /// Links that one list may have.
    pub(super) fn share(&self) -> usize { self.share }

    /// The use cases beneath `case` that have `thing`.
    pub(super) fn owners(
        &self,
        case: &NamedNode,
        kind: Kind,
        thing: &NamedNode,
    ) -> impl Iterator<Item = &'a NamedNode> {
        self.part(case, kind)
            .into_iter()
            .flat_map(move |(index, part)| {
                let list = &self.lists[index];
                list.owners(thing, &part.range)
                    .iter()
                    .map(|place| list.pairs[*place].0)
            })
    }

    /// The most links one list may have, so that all have `links` at most:
    /// short lists are complete before a long one gets more.
    fn fair(
        &self,
        links: usize,
        others: impl IntoIterator<Item = usize>,
    ) -> usize {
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
            .chain(others)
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
    fn what_a_list_has_no_room_for_is_counted() {
        let [case, one, two] = ["case", "one", "two"].map(iri);
        let things = ["a", "b", "a", "c", "own"].map(iri);
        let list = List::from_pairs(
            [&one, &one, &two, &two, &two].into_iter().zip(&things),
        );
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
            beneath.fair(links, [])
        };
        assert_eq!(share(&[10, 20], 60), usize::MAX);
        assert_eq!(share(&[10, 20, 200], 160), 100);
        assert_eq!(share(&[200, 200], 100), 50);
        assert_eq!(share(&[], 0), usize::MAX);
    }
}
