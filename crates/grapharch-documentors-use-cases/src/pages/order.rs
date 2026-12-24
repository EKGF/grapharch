//! The use cases in the order of their tree, in which each one is followed
//! by all beneath it.
use {
    super::model::Model,
    oxrdf::NamedNode,
    std::{collections::BTreeMap, ops::Range},
};

/// Each use case once: a use case with several parents is beneath the first,
/// and one that is beneath itself is at the top.
#[derive(Default)]
pub(super) struct Order<'a> {
    // bounded: the use cases.
    cases: Vec<&'a NamedNode>,
    /// Where the part of the tree under each of `cases` ends.
    // bounded: the use cases.
    ends: Vec<usize>,
    // bounded: the use cases.
    at:    BTreeMap<&'a NamedNode, usize>,
}

impl<'a> Order<'a> {
    pub(super) fn new(model: &'a Model) -> Self {
        let mut order = Self::default();
        // Use cases to visit; those with a place are to be closed.
        // bounded: the use cases.
        let mut open: Vec<(&NamedNode, Option<usize>)> =
            model.roots.iter().rev().map(|root| (root, None)).collect(); // bounded: the use cases at the top.
        while let Some((iri, place)) = open.pop() {
            if let Some(place) = place {
                order.ends[place] = order.cases.len();
                continue;
            }
            let Some(case) = model.cases.get(iri) else {
                continue
            };
            let place = order.cases.len();
            order.cases.push(iri);
            order.ends.push(place);
            order.at.insert(iri, place);
            open.push((iri, Some(place)));
            open.extend(case.children.iter().rev().map(|child| (child, None)));
        }
        order
    }

    pub(super) fn cases(&self) -> &[&'a NamedNode] { &self.cases }

    /// The places of each use case and of all beneath it, in this order.
    pub(super) fn parts(&self) -> impl Iterator<Item = Range<usize>> {
        self.ends.iter().enumerate().map(|(at, end)| at..*end)
    }

    /// The places of `case` and of all beneath it.
    pub(super) fn part(&self, case: &NamedNode) -> Range<usize> {
        self.at.get(case).map_or(0..0, |at| *at..self.ends[*at])
    }
}
