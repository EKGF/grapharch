//! What belongs to one use case, gathered from its own statements, from
//! what names it and from its stories.
use {
    super::{
        facts::Facts,
        kind::Kind,
        lifecycle::{State, states},
        model::{Model, Story, UseCase},
        vocabulary::{
            CONFORMS_TO,
            DATA_ELEMENT,
            DATA_ELEMENT_USED_IN,
            DATASET,
            DEFINED_IN,
            GIVEN,
            HAS_OUTCOME,
            HAS_SCENARIO,
            INVOLVED_PERSONA,
            INVOLVEMENT_USE_CASE,
            NAMED_DATA_ELEMENT,
            OUTCOME_CONTRIBUTION,
            OUTCOME_TARGET,
            OUTCOME_USE_CASE,
            OWNS_DATA_ELEMENTS,
            PERSONA_INVOLVED,
            PERSONA_PART_OF,
            SCENARIO_DATASET,
            STORY_CONTRIBUTES,
            STORY_CONTRIBUTION,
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

/// What a use case says that a persona does in it.
pub(super) fn involvement<'a>(
    facts: &'a Facts,
    persona: &NamedNode,
    case: &NamedNode,
) -> Option<&'a str> {
    facts
        .naming(INVOLVED_PERSONA, persona)
        .iter()
        .filter(|link| {
            facts.nodes(link, INVOLVEMENT_USE_CASE).any(|of| of == case)
        })
        .find_map(|link| {
            facts
                .descriptions(link)
                .find(|text| !text.trim().is_empty())
        })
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
    /// The standards it conforms to itself.
    pub(super) standards:  BTreeSet<NamedNode>,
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
                .nodes(&case.object.iri, OWNS_DATA_ELEMENTS)
                .cloned()
                .collect(),
            standards: facts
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
        for element in facts.naming(DATA_ELEMENT_USED_IN, iri) {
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

/// The outcomes a story contributes to: those it names, and those its
/// contributions name.
pub(super) fn outcomes<'a>(
    facts: &'a Facts,
    story: &NamedNode,
) -> BTreeSet<&'a NamedNode> {
    facts
        .nodes(story, HAS_OUTCOME)
        .chain(facts.nodes(story, STORY_CONTRIBUTES))
        .chain(
            facts
                .nodes(story, STORY_CONTRIBUTION)
                .flat_map(|link| facts.nodes(link, OUTCOME_TARGET)),
        )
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
    facts.nodes(parameter, NAMED_DATA_ELEMENT).next()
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
