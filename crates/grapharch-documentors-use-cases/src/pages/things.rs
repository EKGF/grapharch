//! The outcomes, personas and data elements that use cases share, and which
//! use cases and stories use each.
use {
    super::{
        contents::Contents,
        facts::{Facts, anonymous},
        issues::{Issues, Problem},
        kind::Kind,
        model::{Model, slug},
        object::Object,
        routes::{Segment, Segments},
        vocabulary::{OUTCOME_STEREOTYPE, PERSONA_PART_OF, SUB_PERSONA_OF},
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// Where a thing is used.
// bounded: every collection, by the use cases and stories of the website.
#[derive(Default)]
pub(super) struct Uses {
    pub(super) cases:   BTreeSet<NamedNode>,
    pub(super) stories: BTreeSet<NamedNode>,
    /// The stories that take a data element, and that return it.
    pub(super) inputs:  BTreeSet<NamedNode>,
    pub(super) outputs: BTreeSet<NamedNode>,
}

pub(super) struct Thing {
    pub(super) object: Object,
    pub(super) uses:   Uses,
}

/// The things use cases share, by IRI.
#[derive(Default)]
pub(super) struct Things {
    // bounded: the facts of the website.
    pub(super) all: BTreeMap<NamedNode, Thing>,
}

impl Things {
    /// Everything the use cases and stories name, and every declared data
    /// element of `elements`, used or not.
    pub(super) fn new<'a>(
        facts: &Facts,
        model: &Model,
        contents: &BTreeMap<NamedNode, Contents>,
        elements: impl Iterator<Item = &'a NamedNode>,
        issues: &mut Issues,
    ) -> Self {
        let mut outcomes: BTreeMap<NamedNode, Uses> = BTreeMap::new(); // bounded: see `Things`.
        let mut personas: BTreeMap<NamedNode, Uses> = BTreeMap::new(); // bounded: see `Things`.
        let mut used: BTreeMap<NamedNode, Uses> = elements
            .map(|element| (element.clone(), Uses::default()))
            .collect(); // bounded: see `Things`.
        for (case, contents) in contents {
            for (things, stated) in [
                (&mut outcomes, &contents.outcomes),
                (&mut personas, &contents.personas),
            ] {
                for (iri, stated) in stated {
                    if anonymous(iri) {
                        continue;
                    }
                    let uses = things.entry(iri.clone()).or_default();
                    uses.cases.insert(case.clone());
                    uses.stories.extend(stated.stories.iter().cloned());
                }
            }
            for (iri, element) in &contents.elements {
                // A name nothing declares as a data element has no page.
                let Some(uses) = used.get_mut(iri) else {
                    continue
                };
                uses.cases.insert(case.clone());
                uses.inputs.extend(element.inputs.iter().cloned());
                uses.outputs.extend(element.outputs.iter().cloned());
                uses.stories.extend(
                    element.inputs.iter().chain(&element.outputs).cloned(),
                );
            }
        }
        // A persona's page leads to the broader ones, so they have one too.
        let mut pending: Vec<NamedNode> = personas.keys().cloned().collect(); // bounded: see `Things`.
        while let Some(persona) = pending.pop() {
            for broader in facts.nodes(&persona, SUB_PERSONA_OF) {
                if !anonymous(broader) && !personas.contains_key(broader) {
                    personas.insert(broader.clone(), Uses::default());
                    pending.push(broader.clone());
                }
            }
        }
        let mut things = Self::default();
        things.outcomes(facts, model, outcomes, issues);
        things.add(
            facts,
            Kind::Persona,
            personas,
            issues,
            |iri, uses| {
                facts
                    .nodes(iri, PERSONA_PART_OF)
                    .find(|case| model.cases.contains_key(*case))
                    .cloned()
                    .or_else(|| only(&uses.cases).cloned())
            },
        );
        things.add(facts, Kind::DataElement, used, issues, |_, _| {
            None
        });
        things
    }

    /// Outcomes are beneath their stereotype, as use cases are. Different use
    /// cases often have an outcome of the same name: then each that belongs
    /// to one use case has that use case in its name.
    fn outcomes(
        &mut self,
        facts: &Facts,
        model: &Model,
        outcomes: BTreeMap<NamedNode, Uses>,
        issues: &mut Issues,
    ) {
        let mut wanted: BTreeMap<(String, Segment), Vec<(NamedNode, Uses)>> =
            BTreeMap::new(); // bounded: the outcomes.
        let mut unknown: BTreeMap<&NamedNode, usize> = BTreeMap::new(); // bounded: the outcomes.
        for (iri, uses) in outcomes {
            let stereotype = facts.nodes(&iri, OUTCOME_STEREOTYPE).next();
            if let Some(stereotype) = stereotype &&
                !facts.describes(stereotype)
            {
                *unknown.entry(stereotype).or_default() += 1;
            }
            // An outcome that says no more than that it is one is directly
            // beneath the kind.
            let group = stereotype
                .map(|stereotype| {
                    Segment::of(
                        slug(facts, stereotype),
                        facts.label(stereotype),
                        stereotype,
                    )
                })
                .filter(|group| {
                    group.as_str() != Kind::Outcome.root().trim_matches('/')
                })
                .map_or_else(String::new, |group| {
                    format!("{}/", group.as_str())
                });
            wanted
                .entry((group, Self::segment(facts, &iri)))
                .or_default()
                .push((iri, uses));
        }
        for (stereotype, count) in unknown {
            issues.unknown_stereotype(
                stereotype,
                count,
                ("outcome", "outcomes"),
            );
        }
        let mut segments: BTreeMap<String, Segments> = BTreeMap::new(); // bounded: stereotypes in use.
        // Names that are unique keep them, whatever the others become.
        let (alone, clashing): (Vec<_>, Vec<_>) =
            wanted.into_iter().partition(|(_, same)| same.len() == 1); // bounded: the outcomes.
        for ((group, name), same) in alone.into_iter().chain(clashing) {
            let clash = same.len() > 1;
            for (iri, uses) in same {
                let home =
                    only(&uses.cases).and_then(|iri| model.cases.get(iri));
                let name = match home.filter(|_| clash) {
                    Some(case) => name.after(case.segment()),
                    None => name.clone(),
                };
                self.insert(
                    facts,
                    Kind::Outcome,
                    (iri, uses),
                    home.map(|case| case.object.iri.clone()),
                    (&group, name),
                    segments.entry(group.clone()).or_default(),
                    issues,
                );
            }
        }
    }

    /// The segment a thing's slug or name spells.
    fn segment(facts: &Facts, iri: &NamedNode) -> Segment {
        Segment::of(slug(facts, iri), facts.named(iri).as_deref(), iri)
    }

    fn add(
        &mut self,
        facts: &Facts,
        kind: Kind,
        things: BTreeMap<NamedNode, Uses>,
        issues: &mut Issues,
        home: impl Fn(&NamedNode, &Uses) -> Option<NamedNode>,
    ) {
        let mut segments = Segments::default();
        for (iri, uses) in things {
            let home = home(&iri, &uses);
            let segment = Self::segment(facts, &iri);
            self.insert(
                facts,
                kind,
                (iri, uses),
                home,
                ("", segment),
                &mut segments,
                issues,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn insert(
        &mut self,
        facts: &Facts,
        kind: Kind,
        (iri, uses): (NamedNode, Uses),
        home: Option<NamedNode>,
        (group, wanted): (&str, Segment),
        segments: &mut Segments,
        issues: &mut Issues,
    ) {
        let title = facts.title(&iri);
        let (segment, taken) = segments.assign(wanted, &iri);
        let route = format!("{}{group}{}/", kind.root(), segment.as_str());
        if let Some(owner) = taken {
            issues.add(
                Problem::SlugCollision,
                &iri,
                format!(
                    "{:?} and {title:?} have the same address; {title:?} is \
                     at {route}",
                    facts.title(&owner)
                ),
            );
        }
        self.all.insert(iri.clone(), Thing {
            object: Object {
                kind,
                badge: Some(match kind {
                    Kind::Outcome => {
                        stereotype(facts, &iri)
                            .unwrap_or_else(|| "Outcome".to_owned())
                    },
                    Kind::Persona => "Persona".to_owned(),
                    _ => "Data Element Concept".to_owned(),
                }),
                iri,
                title,
                route,
                home,
            },
            uses,
        });
    }

    pub(super) fn get(&self, iri: &NamedNode) -> Option<&Thing> {
        self.all.get(iri)
    }

    pub(super) fn of(&self, kind: Kind) -> impl Iterator<Item = &Thing> {
        self.all
            .values()
            .filter(move |thing| thing.object.kind == kind)
    }
}

/// The one member of a set that has one.
fn only(set: &BTreeSet<NamedNode>) -> Option<&NamedNode> {
    set.first().filter(|_| set.len() == 1)
}

/// What kind of outcome `outcome` is, such as a goal or a benefit.
pub(super) fn stereotype(facts: &Facts, outcome: &NamedNode) -> Option<String> {
    facts
        .nodes(outcome, OUTCOME_STEREOTYPE)
        .next()
        .map(|stereotype| facts.title(stereotype))
}
