//! The states that use cases and stories are in, and where these are in
//! their lifecycle.
use {
    super::{
        facts::Facts,
        vocabulary::{
            CURRENT_STATE,
            DEPLOYED,
            DEPLOYED_LIFECYCLE,
            FOLLOWS_LIFECYCLE,
            IN_LIFECYCLE,
            IN_STATE,
            LIFECYCLE_STATE,
            ORDER,
            PHASE,
        },
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// One state of the lifecycle a use case follows.
pub(super) struct State {
    pub(super) iri:     NamedNode,
    pub(super) current: bool,
}

/// Whether a thing is past the first phase of its lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Progress {
    /// It follows no lifecycle and is in no state.
    NoLifecycle,
    /// Its state is in the first phase.
    Planning,
    /// One of its states is in a later phase.
    Later,
    /// Nothing states where its state is among the phases, or its state.
    Unknown,
}

/// The progress of many things, which share a few states.
#[derive(Default)]
pub(super) struct Phases<'a> {
    // bounded: the states in use.
    states: BTreeMap<&'a NamedNode, Progress>,
}

impl<'a> Phases<'a> {
    pub(super) fn progress(
        &mut self,
        facts: &'a Facts,
        iri: &NamedNode,
    ) -> Progress {
        let current = current_states(facts, iri);
        if current.is_empty() {
            return if facts.nodes(iri, FOLLOWS_LIFECYCLE).next().is_some() {
                Progress::Unknown
            } else {
                Progress::NoLifecycle
            };
        }
        let mut found = Progress::Unknown;
        for state in current {
            let progress = *self
                .states
                .entry(state)
                .or_insert_with(|| Self::of_state(facts, state));
            match progress {
                Progress::Later => return progress,
                Progress::Planning => found = progress,
                _ => {},
            }
        }
        found
    }

    fn of_state(facts: &Facts, state: &NamedNode) -> Progress {
        let phases = phases(facts, state);
        let own = facts
            .nodes(state, PHASE)
            .next()
            .and_then(|phase| phases.get(phase).copied().flatten());
        let mut orders: Vec<i64> = phases.values().copied().flatten().collect(); // bounded: the declared phases.
        orders.sort_unstable();
        // One phase, or two in the same place, say nothing about which is
        // the first.
        match (own, orders.as_slice()) {
            (Some(own), [first, second, ..])
                if first < second && orders.len() == phases.len() =>
            {
                if own == *first {
                    Progress::Planning
                } else {
                    Progress::Later
                }
            },
            _ => Progress::Unknown,
        }
    }
}

/// The name of the phase a state is in, and its position among the phases
/// of the lifecycle, in the order of their first states.
pub(super) fn phase(
    facts: &Facts,
    state: &NamedNode,
) -> Option<(String, usize)> {
    let phase = facts.nodes(state, PHASE).next()?;
    let mut phases: Vec<_> = phases(facts, state).into_iter().collect(); // bounded: the declared phases.
    phases
        .sort_by_key(|(iri, order)| (order.unwrap_or(i64::MAX), iri.as_str()));
    let position = phases.iter().position(|(iri, _)| *iri == phase)?;
    Some((facts.title(phase), position))
}

/// The phases of the lifecycle that a state is in, each with the place of its
/// first state, when that is stated.
fn phases<'a>(
    facts: &'a Facts,
    state: &'a NamedNode,
) -> BTreeMap<&'a NamedNode, Option<i64>> {
    let lifecycles: BTreeSet<&NamedNode> =
        facts.nodes(state, IN_LIFECYCLE).collect(); // bounded: one state's facts.
    let mut first: BTreeMap<&NamedNode, Option<i64>> = BTreeMap::new(); // bounded: the declared phases.
    for other in facts.instances(LIFECYCLE_STATE).iter().chain([state]) {
        if !lifecycles.is_empty() &&
            other != state &&
            !facts
                .nodes(other, IN_LIFECYCLE)
                .any(|lifecycle| lifecycles.contains(lifecycle))
        {
            continue;
        }
        for phase in facts.nodes(other, PHASE) {
            let order = order(facts, other);
            let known = first.entry(phase).or_insert(order);
            *known = (*known).into_iter().chain(order).min();
        }
    }
    first
}

/// The position of a state in its lifecycle, when it is stated.
pub(super) fn order(facts: &Facts, state: &NamedNode) -> Option<i64> {
    facts
        .text(state, ORDER)
        .and_then(|order| order.trim().parse().ok())
}

/// Whether what is in `state` can be deployed, now or in another state of
/// the same lifecycle.
pub(super) fn can_be_deployed(facts: &Facts, state: &NamedNode) -> bool {
    let deployed = NamedNode::new_unchecked(DEPLOYED);
    *state == deployed ||
        facts.nodes(state, IN_LIFECYCLE).any(|lifecycle| {
            lifecycle.as_str() == DEPLOYED_LIFECYCLE ||
                facts
                    .nodes(&deployed, IN_LIFECYCLE)
                    .any(|known| known == lifecycle)
        })
}

/// The states a use case or story is in now: what it is in is the occurrence
/// of entering a state, which names the state.
pub(super) fn current_states<'a>(
    facts: &'a Facts,
    iri: &NamedNode,
) -> BTreeSet<&'a NamedNode> {
    facts
        .nodes(iri, IN_STATE)
        .flat_map(|entered| facts.nodes(entered, CURRENT_STATE))
        .collect() // bounded: one resource's facts.
}

/// The states of the lifecycle a use case or story is in, in order, with the
/// current one marked; none when no current state is stated.
pub(super) fn states(facts: &Facts, iri: &NamedNode) -> Vec<State> {
    let current = current_states(facts, iri);
    if current.is_empty() {
        return Vec::new();
    }
    let lifecycles: BTreeSet<&NamedNode> = current
        .iter()
        .flat_map(|state| facts.nodes(state, IN_LIFECYCLE))
        .collect(); // bounded: one use case's facts.
    // The states of the same lifecycle, when the current state names one.
    let mut states: Vec<&NamedNode> = facts
        .instances(LIFECYCLE_STATE)
        .iter()
        .filter(|state| {
            lifecycles.is_empty() ||
                facts
                    .nodes(state, IN_LIFECYCLE)
                    .any(|lifecycle| lifecycles.contains(lifecycle))
        })
        .chain(current.iter().copied())
        .collect(); // bounded: the declared states.
    states.sort();
    states.dedup();
    states.sort_by_key(|state| {
        (
            order(facts, state).unwrap_or(i64::MAX),
            facts.title(state),
        )
    });
    states
        .into_iter()
        .map(|state| {
            State {
                iri:     state.clone(),
                current: current.contains(state),
            }
        })
        .collect()
}
