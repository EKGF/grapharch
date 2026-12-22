//! What belongs to one use case, gathered from its own statements, from
//! what names it and from its stories.
use {
    super::{
        facts::Facts,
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
            OUTCOME_TARGET,
            OUTCOME_USE_CASE,
            OWNS_CONCEPTS,
            PERSONA_INVOLVED,
            PERSONA_PART_OF,
            SCENARIO_DATASET,
            STORY_CONTRIBUTES,
            STORY_IMPLEMENTED_BY,
            STORY_INPUT,
            STORY_OUTPUT,
            STORY_PERSONA,
            STORY_PROVIDED_BY,
            UC_USED_IN,
            WORKFLOW,
        },
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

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

/// Why one use case depends on another.
#[derive(Default)]
pub(super) struct Dependency {
    /// A `uc:usedIn` states it.
    pub(super) stated:  bool,
    // bounded: the stories that take input from the other's stories.
    pub(super) stories: BTreeSet<NamedNode>,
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
    pub(super) uses:       BTreeMap<NamedNode, Dependency>,
    pub(super) used_by:    BTreeMap<NamedNode, Dependency>,
    /// The states of its lifecycle, in order, when one of them is current.
    pub(super) states:     Vec<State>,
    pub(super) defined_in: Vec<NamedNode>,
}

impl Contents {
    pub(super) fn of(facts: &Facts, model: &Model, case: &UseCase) -> Self {
        let mut contents = Self {
            sets: facts.nodes(&case.iri, OWNS_CONCEPTS).cloned().collect(),
            profiles: facts.nodes(&case.iri, CONFORMS_TO).cloned().collect(),
            states: states(facts, &case.iri),
            defined_in: facts.nodes(&case.iri, DEFINED_IN).cloned().collect(),
            ..Self::default()
        };
        contents.stated(facts, case);
        for story in
            case.stories.iter().filter_map(|iri| model.stories.get(iri))
        {
            contents.story(facts, model, case, story);
        }
        contents.dependencies(facts, model, case);
        contents
    }

    /// What the use case's own statements, or statements that name it,
    /// attach to it.
    fn stated(&mut self, facts: &Facts, case: &UseCase) {
        let iri = &case.iri;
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

    fn story(
        &mut self,
        facts: &Facts,
        model: &Model,
        case: &UseCase,
        story: &Story,
    ) {
        let iri = &story.iri;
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
            for given in facts.nodes(scenario, GIVEN) {
                for dataset in facts.nodes(given, SCENARIO_DATASET) {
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
        for provider in providers(facts, iri) {
            if let Some(provider) = model.stories.get(provider) &&
                !provider.use_cases.contains(&case.iri)
            {
                self.uses
                    .entry(provider.use_case.clone())
                    .or_default()
                    .stories
                    .insert(iri.clone());
            }
        }
        for consumer in consumers(facts, iri) {
            if let Some(consumer) = model.stories.get(consumer) &&
                !consumer.use_cases.contains(&case.iri)
            {
                self.used_by
                    .entry(consumer.use_case.clone())
                    .or_default()
                    .stories
                    .insert(consumer.iri.clone());
            }
        }
    }

    fn dependencies(&mut self, facts: &Facts, model: &Model, case: &UseCase) {
        for user in facts.nodes(&case.iri, UC_USED_IN) {
            if model.cases.contains_key(user) {
                self.used_by.entry(user.clone()).or_default().stated = true;
            }
        }
        for used in facts.naming(UC_USED_IN, &case.iri) {
            if model.cases.contains_key(used) {
                self.uses.entry(used.clone()).or_default().stated = true;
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

/// The stories whose output a story takes as input.
fn providers<'a>(
    facts: &'a Facts,
    story: &NamedNode,
) -> BTreeSet<&'a NamedNode> {
    facts
        .nodes(story, STORY_INPUT)
        .flat_map(|input| facts.nodes(input, STORY_PROVIDED_BY))
        .collect() // bounded: one story's facts.
}

/// The stories that take a story's output as input.
fn consumers<'a>(
    facts: &'a Facts,
    story: &NamedNode,
) -> BTreeSet<&'a NamedNode> {
    facts
        .naming(STORY_PROVIDED_BY, story)
        .iter()
        .flat_map(|input| facts.naming(STORY_INPUT, input))
        .collect() // bounded: the stories of the website.
}

/// The data element one story input or output names.
pub(super) fn element<'a>(
    facts: &'a Facts,
    parameter: &NamedNode,
) -> Option<&'a NamedNode> {
    facts.nodes(parameter, CONCEPT).next()
}

/// The data elements of a story's inputs or outputs.
fn elements(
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

/// The states a use case or story is in now.
pub(super) fn current_states<'a>(
    facts: &'a Facts,
    iri: &NamedNode,
) -> BTreeSet<&'a NamedNode> {
    facts
        .nodes(iri, IN_STATE)
        .flat_map(|state| {
            let mut states =
                facts.nodes(state, CURRENT_STATE).collect::<Vec<_>>(); // bounded: one resource's facts.
            if states.is_empty() {
                states.push(state);
            }
            states
        })
        .collect() // bounded: one resource's facts.
}

/// The states of the lifecycle `case` is in, in order, with the current
/// one marked; none when no current state is stated.
fn states(facts: &Facts, case: &NamedNode) -> Vec<State> {
    let current = current_states(facts, case);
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
            facts
                .text(state, ORDER)
                .and_then(|order| order.trim().parse::<i64>().ok())
                .unwrap_or(i64::MAX),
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
