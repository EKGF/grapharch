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
        vocabulary::{
            OUTCOME_CONTRIBUTES,
            OUTCOME_STEREOTYPE,
            PERSONA_PART_OF,
            STORY_STEREOTYPE,
            SUB_PERSONA_OF,
            UC_STEREOTYPE,
        },
    },
    grapharch_documentor_support::object_pages::{
        authored::Authored,
        kind::ObjectKind,
        routes::{Segment, Segments},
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

impl Uses {
    /// Add every thing that `property` leads to from one of `things`, at any
    /// distance, when a collected file describes it.
    fn add_broader(
        facts: &Facts,
        things: &mut BTreeMap<NamedNode, Self>,
        property: &str,
    ) {
        let mut pending: Vec<NamedNode> = things.keys().cloned().collect(); // bounded: see `Things`.
        while let Some(thing) = pending.pop() {
            for broader in facts.nodes(&thing, property) {
                if facts.describes(broader) && !things.contains_key(broader) {
                    things.insert(broader.clone(), Self::default());
                    pending.push(broader.clone());
                }
            }
        }
    }

    /// `things` with what identifies each in every build, in that order. A
    /// blank node is identified by what it says and what names it, and comes
    /// after everything with an IRI.
    fn ordered(
        facts: &Facts,
        things: BTreeMap<NamedNode, Self>,
    ) -> Vec<Identified> {
        let mut things: Vec<_> = things
            .into_iter()
            .map(|(iri, uses)| {
                let mut identity = facts.identity(&iri);
                if anonymous(&iri) {
                    for user in uses.cases.iter().chain(&uses.stories) {
                        identity.push('\n');
                        identity.push_str(user.as_str());
                    }
                }
                Identified { identity, iri, uses }
            })
            .collect(); // bounded: see `Things`.
        things.sort_by(|left, right| {
            (anonymous(&left.iri), &left.identity)
                .cmp(&(anonymous(&right.iri), &right.identity))
        });
        things
    }
}

/// A thing with what identifies it in every build.
struct Identified {
    identity: String,
    iri:      NamedNode,
    uses:     Uses,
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
        authored: &Authored,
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
        // The page of a persona or an outcome leads to the broader ones, so
        // they have one too.
        Uses::add_broader(facts, &mut personas, SUB_PERSONA_OF);
        Uses::add_broader(facts, &mut outcomes, OUTCOME_CONTRIBUTES);
        let mut things = Self::default();
        things.outcomes(facts, model, outcomes, authored, issues);
        things.add(
            facts,
            Kind::Persona,
            personas,
            authored,
            issues,
            |iri, uses| {
                facts
                    .nodes(iri, PERSONA_PART_OF)
                    .find(|case| model.cases.contains_key(*case))
                    .cloned()
                    .or_else(|| only(&uses.cases).cloned())
            },
        );
        things.add(
            facts,
            Kind::DataElement,
            used,
            authored,
            issues,
            |_, _| None,
        );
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
        authored: &Authored,
        issues: &mut Issues,
    ) {
        let mut wanted: BTreeMap<(String, Segment), Vec<Identified>> =
            BTreeMap::new(); // bounded: the outcomes.
        let mut unknown: BTreeMap<&NamedNode, usize> = BTreeMap::new(); // bounded: the outcomes.
        for thing in Uses::ordered(facts, outcomes) {
            let iri = &thing.iri;
            let stereotype = facts.nodes(iri, OUTCOME_STEREOTYPE).next();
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
                .entry((group, Self::segment(facts, iri)))
                .or_default()
                .push(thing);
        }
        for (stereotype, count) in unknown {
            issues.undescribed(
                Problem::UnknownStereotype,
                "stereotype",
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
            for thing in same {
                let home = only(&thing.uses.cases)
                    .and_then(|iri| model.cases.get(iri));
                let name = match home.filter(|_| clash) {
                    Some(case) => name.after(case.segment()),
                    None => name.clone(),
                };
                self.insert(
                    facts,
                    Kind::Outcome,
                    thing,
                    home.map(|case| case.object.iri.clone()),
                    segments.entry(group.clone()).or_default(),
                    (&group, name),
                    authored,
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
        authored: &Authored,
        issues: &mut Issues,
        home: impl Fn(&NamedNode, &Uses) -> Option<NamedNode>,
    ) {
        let mut segments = Segments::default();
        for thing in Uses::ordered(facts, things) {
            let home = home(&thing.iri, &thing.uses);
            let segment = Self::segment(facts, &thing.iri);
            self.insert(
                facts,
                kind,
                thing,
                home,
                &mut segments,
                ("", segment),
                authored,
                issues,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn insert(
        &mut self,
        facts: &Facts,
        kind: Kind,
        Identified { identity, iri, uses }: Identified,
        home: Option<NamedNode>,
        segments: &mut Segments,
        (group, wanted): (&str, Segment),
        authored: &Authored,
        issues: &mut Issues,
    ) {
        let title = facts.title(&iri);
        let address = segments.assign(
            authored,
            (kind, &format!("{}{group}", kind.root())),
            wanted,
            &iri,
            &identity,
        );
        issues.address(facts, &iri, &title, &address, "");
        self.all.insert(iri.clone(), Thing {
            object: Object {
                kind,
                badge: Some(
                    match kind {
                        Kind::Outcome => stereotype(facts, kind, &iri),
                        _ => None,
                    }
                    .unwrap_or_else(|| kind.badge().to_owned()),
                ),
                iri,
                title,
                route: address.route,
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

/// What sort of `kind` a use case, an outcome or a story says it is, such as
/// a goal or a query.
pub(super) fn stereotype(
    facts: &Facts,
    kind: Kind,
    iri: &NamedNode,
) -> Option<String> {
    let property = match kind {
        Kind::UseCase => UC_STEREOTYPE,
        Kind::Story => STORY_STEREOTYPE,
        Kind::Outcome => OUTCOME_STEREOTYPE,
        Kind::Persona | Kind::DataElement => return None,
    };
    facts
        .nodes(iri, property)
        .next()
        .map(|stereotype| facts.title(stereotype))
}
