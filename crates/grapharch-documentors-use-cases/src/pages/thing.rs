//! The parts of an outcome, a persona and a data element: what each is, and
//! the use cases and stories that use it.
use {
    super::{
        contents::{contribution, element, involvement, outcomes, requirement},
        evidence,
        issues::Issues,
        kind::{Kind, Part},
        object::{Entry, Object, ObjectBody},
        relations::{Note, Relations},
        site::{MAX_NAMED, Site},
        tables::{
            Extra,
            description,
            rows,
            stories,
            things,
            undescribed,
            use_cases,
        },
        things::Thing,
        vocabulary::{
            ACCOUNTABILITY,
            IN_DATA_ELEMENT_SET,
            OUTCOME_CONTRIBUTES,
            OUTCOME_PRIORITY,
            OWNS_DATA_ELEMENTS,
            PERSONA_PART_OF,
            STORY_INPUT,
            STORY_OUTPUT,
            STORY_PERSONA,
            SUB_PERSONA_OF,
        },
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt::Write,
    },
};

pub(super) struct ThingBody<'a> {
    pub(super) site:  &'a Site<'a>,
    pub(super) thing: &'a Thing,
}

/// Stories named beneath one thing of a row.
const FEW: usize = 3;

/// Things that stories name, each with the stories and what it is to them.
type Through = BTreeMap<NamedNode, Vec<(NamedNode, Option<&'static str>)>>;

/// The badge of an input that is `required` or not.
fn needed(requirement: &str) -> &'static str {
    if requirement == "required" {
        "Required"
    } else {
        "Optional"
    }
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
            Part::DataElementSets => self.sets().count(),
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
                use_cases(
                    site,
                    body,
                    &self.thing.uses.cases,
                    route,
                    |case| {
                        match kind {
                            Kind::Persona => involvement(site.facts, iri, case),
                            _ => contribution(site.facts, iri, case),
                        }
                        .map(super::text::summary)
                    },
                )
            },
            Part::Stories if kind == Kind::DataElement => {
                self.element_stories(body, route)
            },
            Part::Stories => {
                stories(site, body, &self.thing.uses.stories, route, None)
            },
            Part::Outcomes => {
                self.found(body, Kind::Outcome, &self.outcomes(), route)
            },
            Part::Personas => {
                self.found(body, Kind::Persona, &self.personas(), route)
            },
            Part::DataElements => {
                self.found(body, Kind::DataElement, &self.elements(), route)
            },
            Part::DataElementSets => self.data_element_sets(body, route),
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
        let object = &self.thing.object;
        description(self.site, object, body, None, route, issues)?;
        undescribed(self.site, object, body)?;
        let mut rows = Relations::new(self.site, object);
        match object.kind {
            Kind::Outcome => self.outcome(&mut rows)?,
            Kind::Persona => self.persona(&mut rows)?,
            _ => self.element(&mut rows)?,
        }
        rows.write(body)
    }

    fn outcome(&self, rows: &mut Relations<'_>) -> Result<()> {
        let (site, iri) = (self.site, &self.thing.object.iri);
        rows.row(
            ("Aim of", "The use cases meant to achieve it."),
            &self.thing.uses.cases,
            Some(Part::UseCases),
            |case| {
                Note::why(
                    contribution(site.facts, iri, case)
                        .map(super::text::summary)
                        .or_else(|| self.through(case)),
                )
            },
        )?;
        rows.row(
            ("Helped by", "The stories that contribute to it."),
            &self.thing.uses.stories,
            Some(Part::Stories),
            |_| Note::default(),
        )?;
        rows.row(
            (
                "Contributes to",
                "The broader outcomes that it helps achieve.",
            ),
            site.facts
                .nodes(iri, OUTCOME_CONTRIBUTES)
                .filter(|broader| site.facts.describes(broader)),
            None,
            |_| Note::default(),
        )?;
        rows.row(
            (
                "Achieved through",
                "The outcomes that contribute to it.",
            ),
            site.facts.naming(OUTCOME_CONTRIBUTES, iri),
            None,
            |_| Note::default(),
        )?;
        self.shared(
            rows,
            ("Matters to", "Who those stories are for."),
            &self.personas(),
            Part::Personas,
        )?;
        rows.values(
            ("Priority", "How important it is."),
            site.facts.text(iri, OUTCOME_PRIORITY).map(str::to_owned),
        );
        Ok(())
    }

    fn persona(&self, rows: &mut Relations<'_>) -> Result<()> {
        let (site, iri) = (self.site, &self.thing.object.iri);
        let plain = |_: &NamedNode| Note::default();
        rows.row(
            (
                "Performs",
                "The stories that are for this persona.",
            ),
            &self.thing.uses.stories,
            Some(Part::Stories),
            plain,
        )?;
        rows.row(
            (
                "Involved in",
                "The use cases this persona has a part in.",
            ),
            &self.thing.uses.cases,
            Some(Part::UseCases),
            |case| {
                Note::why(
                    involvement(site.facts, iri, case)
                        .map(super::text::summary)
                        .or_else(|| self.through(case)),
                )
            },
        )?;
        self.shared(
            rows,
            (
                "Wants to achieve",
                "What those stories contribute to.",
            ),
            &self.outcomes(),
            Part::Outcomes,
        )?;
        rows.row(
            (
                "Belongs to",
                "The use case that defines this persona.",
            ),
            site.facts.nodes(iri, PERSONA_PART_OF),
            None,
            plain,
        )?;
        rows.mixed(
            (
                "Accountable for",
                "What this persona answers for.",
            ),
            site.facts.nodes(iri, ACCOUNTABILITY),
            plain,
        )?;
        rows.row(
            (
                "More specific than",
                "Broader personas that include it.",
            ),
            site.facts.nodes(iri, SUB_PERSONA_OF),
            None,
            plain,
        )?;
        rows.row(
            (
                "More general than",
                "Narrower personas that it includes.",
            ),
            site.facts.naming(SUB_PERSONA_OF, iri),
            None,
            plain,
        )
    }

    fn element(&self, rows: &mut Relations<'_>) -> Result<()> {
        let (site, iri) = (self.site, &self.thing.object.iri);
        let uses = &self.thing.uses;
        rows.row(
            ("Input of", "The stories that take it."),
            &uses.inputs,
            Some(Part::Stories),
            |story| {
                Note::badge(requirement(site.facts, story, iri).map(needed))
            },
        )?;
        rows.row(
            ("Output of", "The stories that return it."),
            &uses.outputs,
            Some(Part::Stories),
            |_| Note::default(),
        )?;
        rows.row(
            ("Used in", "The use cases that need it."),
            &uses.cases,
            Some(Part::UseCases),
            |case| Note::why(self.through(case)),
        )?;
        rows.row(
            (
                "Belongs to",
                "The sets of data elements it is in.",
            ),
            self.sets(),
            Some(Part::DataElementSets),
            |_| Note::default(),
        )?;
        rows.values(
            ("Identified by", "Its IRI and other identifiers."),
            evidence::names(site.evidence, iri),
        );
        Ok(())
    }

    /// A row of things that the stories of this one name.
    fn shared(
        &self,
        rows: &mut Relations<'_>,
        words: (&str, &str),
        found: &Through,
        part: Part,
    ) -> Result<()> {
        rows.row(words, found.keys(), Some(part), |iri| {
            Note::why(found.get(iri).map(|stories| {
                format!("Through {}", self.stories_of(stories, FEW))
            }))
        })
    }

    /// The stories of `case` that name this thing.
    fn through(&self, case: &NamedNode) -> Option<String> {
        let stories: Vec<(NamedNode, Option<&'static str>)> = self
            .thing
            .uses
            .stories
            .iter()
            .filter(|iri| {
                self.site
                    .model
                    .stories
                    .get(*iri)
                    .is_some_and(|story| story.use_cases.contains(case))
            })
            .map(|iri| (iri.clone(), None))
            .collect(); // bounded: the stories of this thing.
        (!stories.is_empty())
            .then(|| format!("Through {}", self.stories_of(&stories, FEW)))
    }

    fn stories_of(
        &self,
        stories: &[(NamedNode, Option<&'static str>)],
        most: usize,
    ) -> String {
        self.site.first_names(
            stories.iter().map(|(story, role)| (story, *role)),
            most,
            &self.thing.object.route,
        )
    }

    /// What the stories that use this thing name themselves, each with these
    /// stories.
    fn through_stories<'b>(
        &self,
        named: impl Fn(
            &NamedNode,
        ) -> BTreeSet<(&'b NamedNode, Option<&'static str>)>,
    ) -> Through {
        let mut found = Through::new(); // bounded: the facts of these stories.
        for story in &self.thing.uses.stories {
            for (iri, role) in named(story) {
                found
                    .entry(iri.clone())
                    .or_default()
                    .push((story.clone(), role));
            }
        }
        found
    }

    fn outcomes(&self) -> Through {
        self.through_stories(|story| {
            outcomes(self.site.facts, story)
                .into_iter()
                .map(|outcome| (outcome, None))
                .collect()
        })
    }

    fn personas(&self) -> Through {
        self.through_stories(|story| {
            self.site
                .facts
                .nodes(story, STORY_PERSONA)
                .map(|persona| (persona, None))
                .collect()
        })
    }

    fn elements(&self) -> Through {
        let facts = self.site.facts;
        self.through_stories(|story| {
            let named = |property| {
                facts
                    .nodes(story, property)
                    .filter_map(|parameter| element(facts, parameter))
            };
            named(STORY_INPUT)
                .map(|iri| {
                    let role = match requirement(facts, story, iri) {
                        Some("required") => "required input",
                        _ => "optional input",
                    };
                    (iri, Some(role))
                })
                .chain(named(STORY_OUTPUT).map(|iri| (iri, Some("output"))))
                .collect()
        })
    }

    /// The things of `kind` that the stories name, and through which.
    fn found(
        &self,
        body: &mut String,
        kind: Kind,
        found: &Through,
        route: &str,
    ) -> Result<()> {
        let through = |iri: &NamedNode| {
            self.site.first_names(
                found
                    .get(iri)
                    .into_iter()
                    .flatten()
                    .map(|(story, role)| (story, *role)),
                MAX_NAMED,
                route,
            )
        };
        things(
            self.site,
            body,
            kind,
            found.keys(),
            route,
            Some(("Through", &through)),
        )
    }

    fn element_stories(&self, body: &mut String, route: &str) -> Result<()> {
        let uses = &self.thing.uses;
        for (title, used) in
            [("Input of", &uses.inputs), ("Output of", &uses.outputs)]
        {
            if !used.is_empty() {
                writeln!(body, "### {title}\n")?;
                let needed = |story: &NamedNode| {
                    requirement(self.site.facts, story, &self.thing.object.iri)
                        .map_or("—", needed)
                        .to_owned()
                };
                let extra: Extra<'_> =
                    (title == "Input of").then_some(("Needed", &needed));
                stories(self.site, body, used, route, extra)?;
            }
        }
        Ok(())
    }

    fn sets(&self) -> impl Iterator<Item = &NamedNode> {
        self.site
            .facts
            .nodes(&self.thing.object.iri, IN_DATA_ELEMENT_SET)
    }

    fn data_element_sets(&self, body: &mut String, route: &str) -> Result<()> {
        body.push_str(
            "| Data element set | Description | Owned by |\n| --- | --- | --- \
             |\n",
        );
        let site = self.site;
        rows(body, &site.by_title(self.sets()), |body, set| {
            writeln!(
                body,
                "| {} | {} | {} |",
                site.name(set, route),
                site.summary(set),
                site.names(site.facts.naming(OWNS_DATA_ELEMENTS, set), route)
            )?;
            Ok(())
        })
    }
}
