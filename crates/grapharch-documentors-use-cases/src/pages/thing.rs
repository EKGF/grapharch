//! The parts of an outcome, a persona and a data element: what each is, and
//! the use cases and stories that use it.
use {
    super::{
        contents::{elements, outcomes},
        evidence,
        issues::Issues,
        kind::{Kind, Part},
        object::{Object, ObjectBody},
        rail::Entry,
        site::Site,
        tables::{description, facts, rows, stories, things, use_cases},
        text::cell,
        things::{Thing, stereotype},
        vocabulary::{
            ACCOUNTABILITY,
            IN_CONCEPT_SET,
            OUTCOME_CONTRIBUTION,
            OUTCOME_PRIORITY,
            OUTCOME_TARGET,
            OUTCOME_USE_CASE,
            OWNS_CONCEPTS,
            PERSONA_PART_OF,
            STORY_INPUT,
            STORY_OUTPUT,
            STORY_PERSONA,
            SUB_PERSONA_OF,
        },
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::{collections::BTreeSet, fmt::Write},
};

pub(super) struct ThingBody<'a> {
    pub(super) site:  &'a Site<'a>,
    pub(super) thing: &'a Thing,
}

impl ObjectBody for ThingBody<'_> {
    fn object(&self) -> &Object { &self.thing.object }

    fn site(&self) -> &Site<'_> { self.site }

    fn entry(&self, part: Part) -> Entry {
        let iri = &self.thing.object.iri;
        let count = match part {
            Part::UseCases => self.thing.uses.cases.len(),
            Part::Stories => self.thing.uses.stories.len(),
            Part::Outcomes => self.outcomes().len(),
            Part::Personas => self.personas().len(),
            Part::DataElements => self.elements().len(),
            Part::ConceptSets => self.sets().count(),
            Part::Manifestations => {
                self.site.evidence.manifestations(iri).count()
            },
            Part::Sightings => self.site.evidence.sightings_of(iri).count(),
            _ => return Entry::always(part),
        };
        Entry::counted(part, count)
    }

    fn write(
        &self,
        part: Part,
        route: &str,
        body: &mut String,
        issues: &mut Issues,
    ) -> Result<()> {
        let (site, iri) = (self.site, &self.thing.object.iri);
        let kind = self.thing.object.kind;
        match part {
            Part::UseCases => {
                writeln!(
                    body,
                    "Use cases that name this {0}, or have a story that \
                     does.\n",
                    kind.name()
                )?;
                use_cases(
                    site,
                    body,
                    &self.thing.uses.cases,
                    route,
                    |case| self.contribution(case),
                )
            },
            Part::Stories if kind == Kind::DataElement => {
                self.element_stories(body, route)
            },
            Part::Stories => {
                body.push_str(match kind {
                    Kind::Outcome => {
                        "Stories that contribute to this outcome.\n\n"
                    },
                    _ => "Stories this persona has a part in.\n\n",
                });
                stories(site, body, &self.thing.uses.stories, route)
            },
            Part::Outcomes => {
                body.push_str(
                    "What the stories of this persona contribute to.\n\n",
                );
                things(site, body, Kind::Outcome, self.outcomes(), route)
            },
            Part::Personas => {
                body.push_str(
                    "Who the stories that contribute to this outcome are \
                     for.\n\n",
                );
                things(site, body, Kind::Persona, self.personas(), route)
            },
            Part::DataElements => {
                body.push_str(
                    "What these stories take as input or return.\n\n",
                );
                let elements = self.elements();
                things(site, body, Kind::DataElement, &elements, route)
            },
            Part::ConceptSets => self.concept_sets(body, route),
            Part::Manifestations => {
                evidence::manifestations(site.evidence, iri, body)
            },
            Part::Sightings => evidence::sightings(site.evidence, iri, body),
            _ => self.overview(body, route, issues),
        }
    }
}

impl ThingBody<'_> {
    fn overview(
        &self,
        body: &mut String,
        route: &str,
        issues: &mut Issues,
    ) -> Result<()> {
        let (site, uses) = (self.site, &self.thing.uses);
        let object = &self.thing.object;
        description(site, object, body, None, route, issues)?;
        let named = |property| {
            site.names(site.facts.nodes(&object.iri, property), route)
        };
        let listed =
            |iris: &BTreeSet<NamedNode>| site.names(site.by_title(iris), route);
        match object.kind {
            Kind::Outcome => {
                facts(body, [
                    (
                        "Stereotype",
                        stereotype(site.facts, &object.iri).map_or_else(
                            || "—".to_owned(),
                            |title| cell(&title),
                        ),
                    ),
                    (
                        "Priority",
                        site.facts
                            .text(&object.iri, OUTCOME_PRIORITY)
                            .map_or_else(|| "—".to_owned(), cell),
                    ),
                    ("Use cases", listed(&uses.cases)),
                    ("Stories", listed(&uses.stories)),
                ])
            },
            Kind::Persona => {
                facts(body, [
                    ("Belongs to", named(PERSONA_PART_OF)),
                    ("Accountable for", named(ACCOUNTABILITY)),
                    ("More specific than", named(SUB_PERSONA_OF)),
                    (
                        "More general than",
                        site.names(
                            site.facts.naming(SUB_PERSONA_OF, &object.iri),
                            route,
                        ),
                    ),
                    ("Use cases", listed(&uses.cases)),
                    ("Stories", listed(&uses.stories)),
                ])
            },
            _ => {
                evidence::identity(site.evidence, &object.iri, body)?;
                facts(body, [
                    ("Use cases", listed(&uses.cases)),
                    ("Input of", listed(&uses.inputs)),
                    ("Output of", listed(&uses.outputs)),
                    ("Concept set", named(IN_CONCEPT_SET)),
                ])
            },
        }
    }

    /// How `case` says it contributes to this outcome.
    fn contribution(&self, case: &NamedNode) -> Option<String> {
        let facts = self.site.facts;
        facts
            .naming(OUTCOME_TARGET, &self.thing.object.iri)
            .iter()
            .filter(|link| {
                facts.nodes(link, OUTCOME_USE_CASE).any(|of| of == case)
            })
            .find_map(|link| facts.text(link, OUTCOME_CONTRIBUTION))
            .map(super::text::summary)
    }

    /// What the stories that use this thing name themselves.
    fn through_stories<T: Ord>(
        &self,
        named: impl Fn(&NamedNode) -> BTreeSet<T>,
    ) -> BTreeSet<T> {
        self.thing.uses.stories.iter().flat_map(named).collect() // bounded: the facts of these stories.
    }

    fn outcomes(&self) -> BTreeSet<&NamedNode> {
        self.through_stories(|story| outcomes(self.site.facts, story))
    }

    fn personas(&self) -> BTreeSet<&NamedNode> {
        self.through_stories(|story| {
            self.site.facts.nodes(story, STORY_PERSONA).collect()
        })
    }

    fn elements(&self) -> BTreeSet<NamedNode> {
        self.through_stories(|story| {
            let mut used = elements(self.site.facts, story, STORY_INPUT);
            used.extend(elements(self.site.facts, story, STORY_OUTPUT));
            used
        })
    }

    fn element_stories(&self, body: &mut String, route: &str) -> Result<()> {
        let uses = &self.thing.uses;
        for (title, used) in
            [("Input of", &uses.inputs), ("Output of", &uses.outputs)]
        {
            if !used.is_empty() {
                writeln!(body, "### {title}\n")?;
                stories(self.site, body, used, route)?;
            }
        }
        Ok(())
    }

    fn sets(&self) -> impl Iterator<Item = &NamedNode> {
        self.site
            .facts
            .nodes(&self.thing.object.iri, IN_CONCEPT_SET)
    }

    fn concept_sets(&self, body: &mut String, route: &str) -> Result<()> {
        body.push_str(
            "| Concept set | Description | Owned by |\n| --- | --- | --- |\n",
        );
        let site = self.site;
        rows(body, &site.by_title(self.sets()), |body, set| {
            writeln!(
                body,
                "| {} | {} | {} |",
                site.name(set, route),
                site.summary(set),
                site.names(site.facts.naming(OWNS_CONCEPTS, set), route)
            )?;
            Ok(())
        })
    }
}
