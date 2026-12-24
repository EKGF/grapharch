//! The stories through which a use case, and those beneath it, have an
//! outcome or a persona, and what those stories say about it.
use {
    super::{
        contents::{Contents, Stated, elements, outcomes},
        facts::Facts,
        lifecycle::{current_states, order},
        order::Order,
        vocabulary::{STORY_INPUT, STORY_OUTPUT, STORY_PERSONA},
    },
    grapharch_core::measure::{Measure, NOT_STATED},
    oxrdf::NamedNode,
    std::{
        cmp::Reverse,
        collections::{BTreeMap, BTreeSet},
        ops::Range,
    },
};

/// The stories of each thing, with the place of their use case in the tree.
#[derive(Default)]
pub(super) struct Reach<'a> {
    // bounded: the facts of the use cases.
    stories: BTreeMap<&'a NamedNode, Vec<(usize, &'a NamedNode)>>,
}

impl<'a> Reach<'a> {
    pub(super) fn of(
        order: &Order<'a>,
        contents: &'a BTreeMap<NamedNode, Contents>,
        things: fn(&Contents) -> &BTreeMap<NamedNode, Stated>,
    ) -> Self {
        let mut reach = Self::default();
        for (at, case) in order.cases().iter().enumerate() {
            for (thing, stated) in things(&contents[*case]) {
                reach
                    .stories
                    .entry(thing)
                    .or_default()
                    .extend(stated.stories.iter().map(|story| (at, story)));
            }
        }
        reach
    }

    /// The stories of `thing` in a part of the tree, each once.
    pub(super) fn within(
        &self,
        thing: &NamedNode,
        part: &Range<usize>,
    ) -> Through<'a> {
        let stories = self.stories.get(thing).map_or(&[][..], Vec::as_slice);
        let first = stories.partition_point(|(at, _)| *at < part.start);
        let last = stories.partition_point(|(at, _)| *at < part.end);
        Through(
            stories[first..last]
                .iter()
                .map(|(_, story)| *story)
                .collect(), // bounded: the stories.
        )
    }
}

/// Stories that all have one thing.
// bounded: the stories of the website.
pub(super) struct Through<'a>(BTreeSet<&'a NamedNode>);

impl Through<'_> {
    pub(super) fn stories(&self) -> usize { self.0.len() }

    pub(super) fn personas(&self, facts: &Facts) -> usize {
        self.0
            .iter()
            .flat_map(|story| facts.nodes(story, STORY_PERSONA))
            .collect::<BTreeSet<_>>() // bounded: the personas.
            .len()
    }

    pub(super) fn outcomes(&self, facts: &Facts) -> usize {
        self.0
            .iter()
            .flat_map(|story| outcomes(facts, story))
            .collect::<BTreeSet<_>>() // bounded: the outcomes.
            .len()
    }

    pub(super) fn elements(&self, facts: &Facts) -> usize {
        self.0
            .iter()
            .flat_map(|story| {
                [STORY_INPUT, STORY_OUTPUT]
                    .into_iter()
                    .flat_map(|property| elements(facts, story, property))
            })
            .collect::<BTreeSet<_>>() // bounded: the data elements.
            .len()
    }

    /// The states the stories are in.
    pub(super) fn far(&self, facts: &Facts) -> Far {
        if self.0.is_empty() {
            return Far::NoStory;
        }
        // Each story counts once, in the last of its states.
        let mut states: BTreeMap<String, (Option<i64>, usize)> =
            BTreeMap::new(); // bounded: the declared states.
        let mut unstated = 0;
        for story in &self.0 {
            let last = current_states(facts, story)
                .into_iter()
                .map(|state| (order(facts, state), Reverse(facts.title(state))))
                .max();
            match last {
                Some((order, Reverse(title))) => {
                    let (known, count) = states.entry(title).or_default();
                    *known = order.max(*known);
                    *count += 1;
                },
                None => unstated += 1,
            }
        }
        if states.is_empty() {
            return Far::NotStated;
        }
        let mut states: Vec<_> = states.into_iter().collect(); // bounded: the declared states.
        // The furthest first; a state that has no place comes after.
        states.sort_by_key(|(_, (order, _))| Reverse(*order));
        Measure::parts(
            states
                .into_iter()
                .map(|(title, (_, count))| (title, count))
                .chain(
                    (unstated > 0).then(|| (NOT_STATED.to_owned(), unstated)),
                ),
        )
        .map_or(Far::NotStated, Far::States)
    }
}

/// How far something is, as far as its stories say.
pub(super) enum Far {
    NoStory,
    /// No story says in which state it is.
    NotStated,
    States(Measure),
}
