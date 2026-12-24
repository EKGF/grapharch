//! What the use cases beneath a use case have, read once from the tree: the
//! things of a use case and of all beneath it are next to each other.
use {
    super::{
        budget,
        contents::Contents,
        kind::Kind,
        list::List,
        model::Model,
        order::Order,
    },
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
/// Rows that each list has, however many links the others need.
const LEAST: usize = 3;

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
    /// The links of the rows, each once.
    links:           usize,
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
    /// `linked` are the others that the row of a thing links.
    pub(super) fn new(
        model: &'a Model,
        contents: &'a BTreeMap<NamedNode, Contents>,
        order: &Order<'a>,
        linked: impl Fn(Kind, &NamedNode) -> Vec<&'a NamedNode>,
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
        beneath.share = usize::MAX;
        // What each list costs is known when its rows are read.
        let needs: Vec<usize> = beneath
            .parts
            .keys()
            .flat_map(|iri| {
                let (beneath, linked) = (&beneath, &linked);
                KINDS.iter().map(move |kind| {
                    let own = contents[*iri]
                        .things(&model.cases[*iri], *kind)
                        .into_iter()
                        .collect(); // bounded: one use case's facts.
                    beneath
                        .of(iri, *kind, &own, |thing| linked(*kind, thing))
                        .links
                })
            })
            .collect(); // bounded: one for each use case and kind.
        beneath.share = budget::share(budget::BENEATH, needs);
        beneath
    }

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
            let mut needed = links + 1;
            for other in owners.iter().copied().chain(linked(thing)) {
                needed += usize::from(others.insert(other));
            }
            if needed > self.share && rows.len() >= LEAST {
                break;
            }
            links = needed;
            rows.push(Row {
                thing,
                others: places.len() - owners.len(),
                owners,
            });
        }
        Found { more: part.things - rows.len(), rows, links }
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{
            super::{contents::Stated, model::UseCase, object::Object},
            *,
        },
        std::array,
    };

    fn iri(name: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("urn:example:{name}"))
    }

    /// `cases` use cases, each beneath the one that `parent` says, and with
    /// `stories` stories of one persona and one outcome each.
    fn tree(
        cases: usize,
        stories: usize,
        parent: impl Fn(usize) -> usize,
    ) -> (Model, BTreeMap<NamedNode, Contents>) {
        const SHARED: usize = 40;
        let (mut model, mut contents) = (Model::default(), BTreeMap::new());
        let name = |case: usize| iri(&format!("case-{case}"));
        for case in 0..cases {
            let stories: Vec<usize> =
                (case * stories..(case + 1) * stories).collect();
            let of = |kind: &str| -> BTreeMap<NamedNode, Stated> {
                stories
                    .iter()
                    .map(|story| {
                        let thing = iri(&format!("{kind}-{}", story % SHARED));
                        (thing, Stated::default())
                    })
                    .collect()
            };
            contents.insert(name(case), Contents {
                outcomes: of("outcome"),
                personas: of("persona"),
                ..Contents::default()
            });
            model.cases.insert(name(case), UseCase {
                object:   Object {
                    kind:  Kind::UseCase,
                    iri:   name(case),
                    title: String::new(),
                    badge: None,
                    route: String::new(),
                    home:  None,
                },
                parent:   None,
                also_in:  Vec::new(),
                also_has: Vec::new(),
                children: Vec::new(),
                stories:  stories
                    .iter()
                    .map(|story| iri(&format!("story-{story}")))
                    .collect(),
            });
            if case > 0 {
                let parent = name(parent(case));
                let parent = model.cases.get_mut(&parent).unwrap();
                parent.children.push(name(case));
            }
        }
        model.roots.push(name(0));
        (model, contents)
    }

    /// What the lists of each use case have and leave out, by kind.
    fn lists(
        model: &Model,
        contents: &BTreeMap<NamedNode, Contents>,
    ) -> (Vec<[(usize, usize); KINDS.len()]>, usize) {
        let order = Order::new(model);
        // One of forty personas for each story.
        let personas: Vec<NamedNode> =
            (0..40).map(|at| iri(&format!("persona-{at}"))).collect();
        let personas = &personas;
        let linked = |kind: Kind, thing: &NamedNode| {
            let story = thing.as_str().rsplit('-').next().unwrap();
            let story: usize = story.parse().unwrap();
            (kind == Kind::Story)
                .then(|| &personas[story % 40])
                .into_iter()
                .collect()
        };
        let beneath = Beneath::new(model, contents, &order, linked);
        let mut links = 0;
        let found = order
            .cases()
            .iter()
            .map(|case| {
                array::from_fn(|index| {
                    let kind = KINDS[index];
                    let own = contents[*case]
                        .things(&model.cases[*case], kind)
                        .into_iter()
                        .collect();
                    let found = beneath
                        .of(case, kind, &own, |thing| linked(kind, thing));
                    links += found.links;
                    (found.rows.len(), found.more)
                })
            })
            .collect();
        (found, links)
    }

    #[test]
    fn a_large_tree_leaves_out_only_what_a_page_cannot_hold() {
        // 1,000 use cases with 8 stories each, 8 beneath one another.
        let (model, contents) = tree(1000, 8, |case| (case - 1) / 8);
        let (found, links) = lists(&model, &contents);
        assert_eq!(found[0], [(500, 7492), (32, 0), (32, 0), (0, 0)]);
        for list in found.iter().flatten() {
            assert!(list.1 == 0 || list.0 == MOST, "{list:?}");
        }
        assert!(links <= budget::BENEATH, "{links}");
    }

    #[test]
    fn no_list_of_a_long_chain_is_empty() {
        let (model, contents) = tree(400, 20, |case| case - 1);
        let (found, links) = lists(&model, &contents);
        for lists in &found {
            for (rows, more) in lists {
                assert!(*more == 0 || *rows >= LEAST, "{rows} {more}");
            }
            // What is short is complete.
            assert_eq!(lists[1].1 + lists[2].1, 0);
        }
        assert!(found[0][0].1 > 0);
        assert!(links <= budget::BENEATH, "{links}");
    }

    #[test]
    fn what_a_list_has_no_room_for_is_counted() {
        let case = iri("case");
        let owners = ["one", "two"].map(iri);
        let things = ["a", "b", "a", "c", "d", "e", "own"].map(iri);
        let [one, two] = &owners;
        let list = List::from_pairs(
            [one, one, two, two, two, two, two].into_iter().zip(&things),
        );
        let mut beneath = Beneath {
            parts: BTreeMap::from([(&case, {
                let mut parts: [Part; KINDS.len()] = Default::default();
                parts[1] = Part { range: 0..7, things: 5 };
                parts
            })]),
            ..Beneath::default()
        };
        beneath.lists[1] = list;
        let own = BTreeSet::from([&things[6]]);
        // Row a has three links, and each other row one.
        for (share, listed) in [(0, LEAST), (5, 3), (6, 4), (7, 5)] {
            beneath.share = share;
            let found = beneath.of(&case, Kind::Outcome, &own, |_| Vec::new());
            assert_eq!(found.rows.len(), listed, "{share}");
            assert_eq!(found.more, 5 - listed, "{share}");
            assert_eq!(found.links, listed + 2);
        }
        assert!(beneath.has(&case, Kind::Outcome));
        assert!(!beneath.has(&case, Kind::Story));
    }
}
