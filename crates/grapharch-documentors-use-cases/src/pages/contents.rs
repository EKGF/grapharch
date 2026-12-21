//! What belongs to one use case, gathered from its own statements, from
//! what names it and from its stories.
use {
    super::{
        facts::Facts,
        model::{Model, Story, UseCase},
        vocabulary::{
            CONCEPT,
            CONFORMS_TO,
            CURRENT_STATE,
            DATASETS,
            DEFINED_IN,
            GIVEN,
            HAS_SCENARIO,
            IN_LIFECYCLE,
            IN_STATE,
            ORDER,
            OUTCOME_TARGET,
            OUTCOME_USE_CASE,
            SCENARIO_DATASET,
            STATES,
            STORY_CONTRIBUTES,
            STORY_IMPLEMENTED_BY,
            STORY_IMPLEMENTS,
            STORY_IN_CONCEPT,
            STORY_INPUT,
            STORY_OUT_CONCEPT,
            STORY_OUTCOME,
            STORY_OUTPUT,
            STORY_PERSONA,
            STORY_PROVIDED_BY,
            STORY_USAGE,
            UC_CONCEPT,
            UC_CONCEPT_OF,
            UC_INVOLVED_IN,
            UC_LIFECYCLE_ORDER,
            UC_LIFECYCLE_STATE,
            UC_OUTCOME,
            UC_OUTCOME_LINK,
            UC_OWNS,
            UC_PERSONA,
            UC_USED_BY,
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
    /// A `uc:isUsedIn` states it.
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
            sets: facts.nodes(&case.iri, UC_OWNS).cloned().collect(),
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
        let mut outcomes: Vec<&NamedNode> =
            facts.nodes(iri, UC_OUTCOME).collect(); // bounded: see the type.
        for link in facts.nodes(iri, UC_OUTCOME_LINK) {
            outcomes.extend(facts.nodes(link, OUTCOME_TARGET));
        }
        for link in facts.naming(OUTCOME_USE_CASE, iri) {
            let mut targets = facts.nodes(link, OUTCOME_TARGET).peekable();
            if targets.peek().is_none() {
                outcomes.push(link);
            }
            outcomes.extend(targets);
        }
        for outcome in outcomes {
            self.outcomes.entry(outcome.clone()).or_default().by_case = true;
        }
        for persona in facts
            .nodes(iri, UC_PERSONA)
            .chain(facts.naming(UC_INVOLVED_IN, iri))
        {
            self.personas.entry(persona.clone()).or_default().by_case = true;
        }
        for element in facts
            .nodes(iri, UC_CONCEPT)
            .chain(facts.naming(UC_CONCEPT_OF, iri))
        {
            self.elements.entry(element.clone()).or_default().by_case = true;
        }
        for used in facts.naming(UC_USED_IN, iri) {
            if DATASETS.iter().any(|class| facts.is_a(used, class)) {
                self.datasets.entry(used.clone()).or_default().by_case = true;
            } else if facts.is_a(used, WORKFLOW) {
                self.workflows.entry(used.clone()).or_default().by_case = true;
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
        for element in elements(facts, iri, STORY_INPUT, STORY_IN_CONCEPT) {
            self.elements
                .entry(element)
                .or_default()
                .inputs
                .push(iri.clone());
        }
        for element in elements(facts, iri, STORY_OUTPUT, STORY_OUT_CONCEPT) {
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
        for user in facts.nodes(&case.iri, UC_USED_BY) {
            if model.cases.contains_key(user) {
                self.used_by.entry(user.clone()).or_default().stated = true;
            }
        }
        for used in facts.naming(UC_USED_BY, &case.iri) {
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
        .nodes(story, STORY_OUTCOME)
        .chain(facts.nodes(story, STORY_CONTRIBUTES))
        .collect() // bounded: one story's facts.
}

/// The implementations of a story.
pub(super) fn implementations<'a>(
    facts: &'a Facts,
    story: &NamedNode,
) -> BTreeSet<&'a NamedNode> {
    facts
        .nodes(story, STORY_IMPLEMENTED_BY)
        .chain(facts.naming(STORY_IMPLEMENTS, story))
        .collect() // bounded: one story's facts.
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
    facts.nodes(parameter, CONCEPT).next().or_else(|| {
        facts
            .nodes(parameter, STORY_USAGE)
            .find_map(|usage| facts.nodes(usage, CONCEPT).next())
    })
}

/// The data elements of a story's inputs or outputs.
fn elements(
    facts: &Facts,
    story: &NamedNode,
    parameters: &str,
    concepts: &str,
) -> BTreeSet<NamedNode> {
    facts
        .nodes(story, parameters)
        .filter_map(|parameter| element(facts, parameter))
        .chain(facts.nodes(story, concepts))
        .cloned()
        .collect() // bounded: one story's facts.
}

/// The states of the lifecycle `case` is in, in order, with the current
/// one marked; none when no current state is stated.
fn states(facts: &Facts, case: &NamedNode) -> Vec<State> {
    let current: BTreeSet<&NamedNode> = facts
        .nodes(case, IN_STATE)
        .flat_map(|state| {
            let mut states =
                facts.nodes(state, CURRENT_STATE).collect::<Vec<_>>(); // bounded: one use case's facts.
            if states.is_empty() {
                states.push(state);
            }
            states
        })
        .chain(facts.nodes(case, UC_LIFECYCLE_STATE))
        .collect(); // bounded: one use case's facts.
    if current.is_empty() {
        return Vec::new();
    }
    let lifecycles: BTreeSet<&NamedNode> = current
        .iter()
        .flat_map(|state| facts.nodes(state, IN_LIFECYCLE))
        .collect(); // bounded: one use case's facts.
    // The states of the same lifecycle, when the current state names one;
    // else those of the same class.
    let mut states: Vec<&NamedNode> = STATES
        .iter()
        .filter(|class| current.iter().any(|state| facts.is_a(state, class)))
        .flat_map(|class| facts.instances(class))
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
            [ORDER, UC_LIFECYCLE_ORDER]
                .iter()
                .find_map(|order| facts.text(state, order))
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
