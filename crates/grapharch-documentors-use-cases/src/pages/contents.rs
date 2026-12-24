//! What belongs to one use case, gathered from its own statements, from
//! what names it and from its stories.
use {
    super::{
        facts::Facts,
        kind::Kind,
        model::{Model, Story, UseCase},
        vocabulary::{
            CONCEPT,
            CONCEPT_USED_IN,
            CONFORMS_TO,
            CURRENT_STATE,
            DATA_ELEMENT,
            DATASET,
            DEFINED_IN,
            GIVEN,
            HAS_OUTCOME,
            HAS_SCENARIO,
            IN_LIFECYCLE,
            IN_STATE,
            INVOLVED_PERSONA,
            INVOLVEMENT_USE_CASE,
            LIFECYCLE_STATE,
            ORDER,
            OUTCOME_CONTRIBUTION,
            OUTCOME_TARGET,
            OUTCOME_USE_CASE,
            OWNS_CONCEPTS,
            PERSONA_INVOLVED,
            PERSONA_PART_OF,
            PHASE,
            SCENARIO_DATASET,
            STORY_CONTRIBUTES,
            STORY_IMPLEMENTED_BY,
            STORY_INPUT,
            STORY_MANDATORY,
            STORY_OUTPUT,
            STORY_PERSONA,
            THEN,
            UC_USED_IN,
            WORKFLOW,
        },
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// How a use case says it contributes to an outcome.
pub(super) fn contribution<'a>(
    facts: &'a Facts,
    outcome: &NamedNode,
    case: &NamedNode,
) -> Option<&'a str> {
    facts
        .naming(OUTCOME_TARGET, outcome)
        .iter()
        .filter(|link| facts.nodes(link, OUTCOME_USE_CASE).any(|of| of == case))
        .find_map(|link| facts.text(link, OUTCOME_CONTRIBUTION))
}

/// Where one thing of a use case is stated.
#[derive(Default)]
pub(super) struct Stated {
    /// The use case's own statements name it.
    pub(super) by_case: bool,
    // bounded: the use case's stories.
    pub(super) stories: Vec<NamedNode>,
}

/// How the stories of a use case use one data element.
#[derive(Default)]
pub(super) struct ElementUse {
    pub(super) by_case: bool,
    // bounded: the use case's stories.
    pub(super) inputs:  Vec<NamedNode>,
    pub(super) outputs: Vec<NamedNode>,
}

/// One state of the lifecycle a use case follows.
pub(super) struct State {
    pub(super) iri:     NamedNode,
    pub(super) current: bool,
}

// bounded: every collection, by the facts of one use case and its stories.
#[derive(Default)]
pub(super) struct Contents {
    pub(super) outcomes:   BTreeMap<NamedNode, Stated>,
    pub(super) personas:   BTreeMap<NamedNode, Stated>,
    /// Scenarios with the story each tests.
    pub(super) scenarios:  Vec<(NamedNode, NamedNode)>,
    pub(super) elements:   BTreeMap<NamedNode, ElementUse>,
    pub(super) workflows:  BTreeMap<NamedNode, Stated>,
    pub(super) datasets:   BTreeMap<NamedNode, Stated>,
    pub(super) sets:       BTreeSet<NamedNode>,
    pub(super) profiles:   BTreeSet<NamedNode>,
    /// Use cases this one uses, and that use this one.
    pub(super) uses:       BTreeSet<NamedNode>,
    pub(super) used_by:    BTreeSet<NamedNode>,
    /// The states of its lifecycle, in order, when one of them is current.
    pub(super) states:     Vec<State>,
    pub(super) defined_in: Vec<NamedNode>,
}

impl Contents {
    /// What `case`, whose contents these are, has of `kind` itself.
    pub(super) fn things<'a>(
        &'a self,
        case: &'a UseCase,
        kind: Kind,
    ) -> Vec<&'a NamedNode> {
        // bounded: the facts of one use case and its stories.
        match kind {
            Kind::Story => case.stories.iter().collect(),
            Kind::Outcome => self.outcomes.keys().collect(),
            Kind::Persona => self.personas.keys().collect(),
            Kind::DataElement => self.elements.keys().collect(),
            Kind::UseCase => Vec::new(),
        }
    }

    pub(super) fn of(facts: &Facts, model: &Model, case: &UseCase) -> Self {
        let mut contents = Self {
            sets: facts
                .nodes(&case.object.iri, OWNS_CONCEPTS)
                .cloned()
                .collect(),
            profiles: facts
                .nodes(&case.object.iri, CONFORMS_TO)
                .cloned()
                .collect(),
            states: states(facts, &case.object.iri),
            defined_in: facts
                .nodes(&case.object.iri, DEFINED_IN)
                .cloned()
                .collect(),
            ..Self::default()
        };
        contents.stated(facts, case);
        for story in
            case.stories.iter().filter_map(|iri| model.stories.get(iri))
        {
            contents.story(facts, story);
        }
        contents.dependencies(facts, model, case);
        contents
    }

    /// What the use case's own statements, or statements that name it,
    /// attach to it.
    fn stated(&mut self, facts: &Facts, case: &UseCase) {
        let iri = &case.object.iri;
        let outcomes = facts.nodes(iri, HAS_OUTCOME).chain(
            facts
                .naming(OUTCOME_USE_CASE, iri)
                .iter()
                .flat_map(|link| facts.nodes(link, OUTCOME_TARGET)),
        );
        for outcome in outcomes {
            self.outcomes.entry(outcome.clone()).or_default().by_case = true;
        }
        let personas = facts.naming(PERSONA_INVOLVED, iri).iter().chain(
            facts
                .naming(INVOLVEMENT_USE_CASE, iri)
                .iter()
                .flat_map(|link| facts.nodes(link, INVOLVED_PERSONA)),
        );
        for persona in personas {
            self.personas.entry(persona.clone()).or_default().by_case = true;
        }
        // Owning a persona does not say that the use case involves it.
        for persona in facts.naming(PERSONA_PART_OF, iri) {
            self.personas.entry(persona.clone()).or_default();
        }
        for element in facts.naming(CONCEPT_USED_IN, iri) {
            self.elements.entry(element.clone()).or_default().by_case = true;
        }
        for used in facts.naming(UC_USED_IN, iri) {
            if facts.is_a(used, DATASET) {
                self.datasets.entry(used.clone()).or_default().by_case = true;
            } else if facts.is_a(used, WORKFLOW) {
                self.workflows.entry(used.clone()).or_default().by_case = true;
            } else if facts.is_a(used, DATA_ELEMENT) {
                self.elements.entry(used.clone()).or_default().by_case = true;
            }
        }
    }

    fn story(&mut self, facts: &Facts, story: &Story) {
        let iri = &story.object.iri;
        for outcome in outcomes(facts, iri) {
            self.outcomes
                .entry(outcome.clone())
                .or_default()
                .stories
                .push(iri.clone());
        }
        for persona in facts.nodes(iri, STORY_PERSONA) {
            self.personas
                .entry(persona.clone())
                .or_default()
                .stories
                .push(iri.clone());
        }
        for scenario in facts.nodes(iri, HAS_SCENARIO) {
            self.scenarios.push((iri.clone(), scenario.clone()));
            // The state before the request and the one after it.
            for state in facts
                .nodes(scenario, GIVEN)
                .chain(facts.nodes(scenario, THEN))
            {
                for dataset in facts.nodes(state, SCENARIO_DATASET) {
                    let stories = &mut self
                        .datasets
                        .entry(dataset.clone())
                        .or_default()
                        .stories;
                    if !stories.contains(iri) {
                        stories.push(iri.clone());
                    }
                }
            }
        }
        for element in elements(facts, iri, STORY_INPUT) {
            self.elements
                .entry(element)
                .or_default()
                .inputs
                .push(iri.clone());
        }
        for element in elements(facts, iri, STORY_OUTPUT) {
            self.elements
                .entry(element)
                .or_default()
                .outputs
                .push(iri.clone());
        }
        for implementation in implementations(facts, iri) {
            if facts.is_a(implementation, WORKFLOW) {
                self.workflows
                    .entry(implementation.clone())
                    .or_default()
                    .stories
                    .push(iri.clone());
            }
        }
    }

    /// The use cases that `uc:usedIn` links this one to. Nothing a story
    /// states makes one use case depend on another: what provides a story is
    /// not thereby a story of another use case.
    fn dependencies(&mut self, facts: &Facts, model: &Model, case: &UseCase) {
        for user in facts.nodes(&case.object.iri, UC_USED_IN) {
            if model.cases.contains_key(user) {
                self.used_by.insert(user.clone());
            }
        }
        for used in facts.naming(UC_USED_IN, &case.object.iri) {
            if model.cases.contains_key(used) {
                self.uses.insert(used.clone());
            }
        }
    }
}

/// The outcomes a story contributes to.
pub(super) fn outcomes<'a>(
    facts: &'a Facts,
    story: &NamedNode,
) -> BTreeSet<&'a NamedNode> {
    facts
        .nodes(story, HAS_OUTCOME)
        .chain(facts.nodes(story, STORY_CONTRIBUTES))
        .collect() // bounded: one story's facts.
}

/// The implementations of a story.
pub(super) fn implementations<'a>(
    facts: &'a Facts,
    story: &NamedNode,
) -> BTreeSet<&'a NamedNode> {
    facts.nodes(story, STORY_IMPLEMENTED_BY).collect() // bounded: one story's facts.
}

/// The data element one story input or output names.
pub(super) fn element<'a>(
    facts: &'a Facts,
    parameter: &NamedNode,
) -> Option<&'a NamedNode> {
    facts.nodes(parameter, CONCEPT).next()
}

/// The data elements of a story's inputs or outputs.
pub(super) fn elements(
    facts: &Facts,
    story: &NamedNode,
    parameters: &str,
) -> BTreeSet<NamedNode> {
    facts
        .nodes(story, parameters)
        .filter_map(|parameter| element(facts, parameter))
        .cloned()
        .collect() // bounded: one story's facts.
}

/// Whether a story must be given a data element, or can do without it;
/// `None` when it is no input of the story.
pub(super) fn requirement(
    facts: &Facts,
    story: &NamedNode,
    wanted: &NamedNode,
) -> Option<&'static str> {
    // An input that does not say it is mandatory is optional.
    facts
        .nodes(story, STORY_INPUT)
        .filter(|input| element(facts, input) == Some(wanted))
        .map(|input| {
            facts
                .text(input, STORY_MANDATORY)
                .is_some_and(|value| matches!(value, "true" | "1"))
        })
        .max()
        .map(|required| if required { "required" } else { "optional" })
}

/// The name of the phase a state is in, and its position among the phases
/// of the lifecycle, in the order of their first states.
pub(super) fn phase(
    facts: &Facts,
    state: &NamedNode,
) -> Option<(String, usize)> {
    let phase = facts.nodes(state, PHASE).next()?;
    let lifecycles: BTreeSet<&NamedNode> =
        facts.nodes(state, IN_LIFECYCLE).collect(); // bounded: one state's facts.
    let mut first: BTreeMap<&NamedNode, i64> = BTreeMap::new(); // bounded: the declared phases.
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
            *known = order.min(*known);
        }
    }
    let mut phases: Vec<_> = first.into_iter().collect(); // bounded: the declared phases.
    phases.sort_by_key(|(iri, order)| (*order, iri.as_str()));
    let position = phases.iter().position(|(iri, _)| *iri == phase)?;
    Some((facts.title(phase), position))
}

/// The position of a state in its lifecycle.
fn order(facts: &Facts, state: &NamedNode) -> i64 {
    facts
        .text(state, ORDER)
        .and_then(|order| order.trim().parse().ok())
        .unwrap_or(i64::MAX)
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
    states.sort_by_key(|state| (order(facts, state), facts.title(state)));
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
