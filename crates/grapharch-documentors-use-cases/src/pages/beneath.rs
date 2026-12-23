//! What the use cases beneath a use case have, read once from the tree: the
//! things of a use case and of all beneath it are next to each other.
use {
    super::{contents::Contents, kind::Kind, model::Model},
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        ops::Range,
    },
};

/// The kinds of thing that a use case shows of those beneath it.
const KINDS: [Kind; 4] =
    [Kind::Story, Kind::Outcome, Kind::Persona, Kind::DataElement];
/// Things that one page reads, so that no tree makes pages slow.
const MOST: usize = 500;

/// What one use case shows of those beneath it.
#[derive(Default)]
pub(super) struct Found<'a> {
    /// Each thing that the use case does not have itself, with the use cases
    /// that have it.
    // bounded: MOST.
    pub(super) things: Vec<(&'a NamedNode, Vec<&'a NamedNode>)>,
    /// Whether there may be others.
    pub(super) more:   bool,
}

impl Found<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.things.is_empty() && !self.more
    }
}

#[derive(Default)]
pub(super) struct Beneath<'a> {
    /// Use cases and what each has, in the order of the tree, by kind.
    // bounded: the facts of the use cases.
    pairs: [Vec<(&'a NamedNode, &'a NamedNode)>; KINDS.len()],
    /// Where the pairs of the use cases beneath each one are.
    // bounded: the use cases.
    places: BTreeMap<&'a NamedNode, [Range<usize>; KINDS.len()]>,
}

impl<'a> Beneath<'a> {
    pub(super) fn new(
        model: &'a Model,
        contents: &'a BTreeMap<NamedNode, Contents>,
    ) -> Self {
        let mut beneath = Self::default();
        // Use cases to visit; those with starts are to be closed.
        // bounded: the use cases.
        let mut open: Vec<(&NamedNode, Option<[usize; KINDS.len()]>)> =
            model.roots.iter().rev().map(|root| (root, None)).collect(); // bounded: the use cases at the top.
        while let Some((iri, starts)) = open.pop() {
            if let Some(starts) = starts {
                let ends = beneath.pairs.each_ref().map(Vec::len);
                beneath.places.insert(
                    iri,
                    std::array::from_fn(|kind| starts[kind]..ends[kind]),
                );
                continue;
            }
            let Some(case) = model.cases.get(iri) else {
                continue
            };
            for (kind, pairs) in KINDS.iter().zip(&mut beneath.pairs) {
                pairs.extend(
                    contents[iri]
                        .things(case, *kind)
                        .into_iter()
                        .map(|thing| (iri, thing)),
                );
            }
            open.push((iri, Some(beneath.pairs.each_ref().map(Vec::len))));
            open.extend(case.children.iter().rev().map(|child| (child, None)));
        }
        beneath
    }

    /// The things of `kind` that use cases beneath `case` have, and `case`,
    /// which has `own`, does not.
    pub(super) fn of(
        &self,
        case: &NamedNode,
        kind: Kind,
        own: &BTreeSet<&NamedNode>,
    ) -> Found<'a> {
        let Some((index, places)) = KINDS
            .iter()
            .position(|known| *known == kind)
            .zip(self.places.get(case))
        else {
            return Found::default();
        };
        let pairs = &self.pairs[index][places[index].clone()];
        let mut found =
            Found { things: Vec::new(), more: pairs.len() > MOST };
        let mut known: BTreeMap<&NamedNode, usize> = BTreeMap::new(); // bounded: MOST.
        for (owner, thing) in pairs.iter().take(MOST) {
            if own.contains(thing) {
                continue;
            }
            let index = *known.entry(thing).or_insert_with(|| {
                found.things.push((*thing, Vec::new()));
                found.things.len() - 1
            });
            found.things[index].1.push(*owner);
        }
        found
    }
}
