//! The parts of a story.
use {
    super::{
        contents::{
            contribution,
            element,
            elements,
            implementations,
            outcomes,
            requirement,
            states,
        },
        issues::Issues,
        kind::{Kind, Part},
        model::Story,
        object::{Object, ObjectBody},
        quality::Quality,
        rail::Entry,
        relations::{Note, Relations},
        scenario::Scenarios,
        sentence,
        site::Site,
        tables::{
            description,
            embed,
            files,
            lifecycle,
            quality,
            stories,
            things,
            undescribed,
            use_cases,
        },
        text::{cell, fenced, summary},
        told::{self, Told},
        vocabulary::{
            COMPANION,
            DEFINED_IN,
            FILE_PATH,
            HAS_SCENARIO,
            QUERY_FLAVOR,
            STORY_INPUT,
            STORY_MANDATORY,
            STORY_OUTPUT,
            STORY_PERSONA,
            STORY_PROVIDED_BY,
            WORKFLOW,
        },
    },
    anyhow::Result,
    grapharch_core::content_blocks::Boundary,
    oxrdf::NamedNode,
    std::{collections::BTreeSet, fmt::Write},
};

pub(super) struct StoryBody<'a> {
    pub(super) site:    &'a Site<'a>,
    pub(super) story:   &'a Story,
    pub(super) quality: Quality,
    /// Query texts by implementation.
    // bounded: one story's implementations.
    pub(super) queries: Vec<(NamedNode, String)>,
    // bounded: one story's files.
    pub(super) notes:   Vec<(String, String)>,
}

impl ObjectBody for StoryBody<'_> {
    fn object(&self) -> &Object { &self.story.object }

    fn site(&self) -> &Site<'_> { self.site }

    fn entry(&self, part: Part) -> Entry {
        let (facts, iri) = (self.site.facts, &self.story.object.iri);
        let count = match part {
            Part::Quality => {
                return Entry::always(part).noted(Some(self.quality.summary()));
            },
            Part::Lifecycle => {
                let states = states(facts, iri);
                return Entry::counted(part, states.len()).noted(
                    states
                        .iter()
                        .find(|state| state.current)
                        .map(|state| facts.title(&state.iri)),
                );
            },
            Part::Personas => facts.nodes(iri, STORY_PERSONA).count(),
            Part::Outcomes => outcomes(facts, iri).len(),
            Part::Inputs => facts.nodes(iri, STORY_INPUT).count(),
            Part::Outputs => facts.nodes(iri, STORY_OUTPUT).count(),
            Part::Scenarios => facts.nodes(iri, HAS_SCENARIO).count(),
            Part::Query => {
                let queries = self.site.queries(iri).count();
                // The page says so when a story that has one names no query
                // that was found.
                return Entry::counted(part, queries).shown(
                    implementations(facts, iri).into_iter().any(
                        |implementation| !facts.is_a(implementation, WORKFLOW),
                    ),
                );
            },
            Part::Dependencies => {
                facts.nodes(iri, STORY_PROVIDED_BY).count() +
                    self.provides().len() +
                    self.story.use_cases.len() -
                    1
            },
            Part::Files => self.files().len(),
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
        let (site, iri) = (self.site, &self.story.object.iri);
        match part {
            Part::Lifecycle => lifecycle(site, body, &states(site.facts, iri)),
            Part::Personas => {
                let personas = site.facts.nodes(iri, STORY_PERSONA);
                things(site, body, Kind::Persona, personas, route, None)
            },
            Part::Outcomes => {
                let outcomes = outcomes(site.facts, iri);
                things(site, body, Kind::Outcome, outcomes, route, None)
            },
            Part::Inputs => self.inputs(body, route),
            Part::Outputs => self.outputs(body, route),
            Part::Scenarios => {
                Scenarios { site, story: iri, route }.write(body)
            },
            Part::Query => self.query(body, route),
            Part::Dependencies => self.dependencies(body, route),
            Part::Files => files(site, body, self.files().into_iter()),
            Part::Quality => {
                quality(site, body, &self.quality, "The story", route)
            },
            _ => self.overview(body, route, issues),
        }
    }
}

impl StoryBody<'_> {
    fn overview(
        &self,
        body: &mut String,
        route: &str,
        issues: &mut Issues,
    ) -> Result<()> {
        let (site, iri) = (self.site, &self.story.object.iri);
        let source = site
            .facts
            .nodes(iri, DEFINED_IN)
            .find_map(|file| site.facts.text(file, FILE_PATH));
        let object = &self.story.object;
        let sentence = match object.told(site) {
            Some(Told { markdown: Some(paragraph), .. }) => {
                let mut quoted = String::new();
                embed(
                    site,
                    &mut quoted,
                    iri,
                    &paragraph,
                    site.origins.get(iri).map(String::as_str).or(source),
                    route,
                    issues,
                )?;
                Some(told::linked(site, iri, quoted.trim(), route))
            },
            Some(wrote) => {
                Some(told::linked(
                    site,
                    iri,
                    &cell(&wrote.words),
                    route,
                ))
            },
            None => sentence::built(site, iri, route),
        };
        if let Some(sentence) = &sentence {
            body.push_str(&Boundary::Sentence.markdown()?);
            body.push_str(sentence.trim());
            body.push('\n');
            body.push_str(&Boundary::End.markdown()?);
        }
        description(site, object, body, source, route, issues)?;
        // A sentence says what the story is.
        if sentence.is_none() {
            undescribed(site, object, body)?;
        }
        self.relations()?.write(body)?;
        for (path, text) in &self.notes {
            embed(site, body, iri, text, Some(path), route, issues)?;
        }
        Ok(())
    }

    /// What the story has to do with others.
    fn relations(&self) -> Result<Relations<'_>> {
        let (site, iri) = (self.site, &self.story.object.iri);
        let facts = site.facts;
        let mut rows = Relations::new(site, &self.story.object);
        let plain = |_: &NamedNode| Note::default();
        rows.row(
            (
                "Performed by",
                "The persona who wants what this story does.",
            ),
            facts.nodes(iri, STORY_PERSONA),
            Some(Part::Personas),
            plain,
        )?;
        rows.row(
            (
                "Part of",
                "The use case that this story belongs to.",
            ),
            &self.story.object.home,
            None,
            plain,
        )?;
        rows.row(
            ("Contributes to", "What it helps achieve."),
            outcomes(facts, iri),
            Some(Part::Outcomes),
            |outcome| {
                let home = self.story.object.home.as_ref();
                Note::why(
                    home.and_then(|case| contribution(facts, outcome, case))
                        .map(summary),
                )
            },
        )?;
        rows.row(
            ("Takes", "The data it is given."),
            &elements(facts, iri, STORY_INPUT),
            Some(Part::Inputs),
            |element| {
                Note::badge(requirement(facts, iri, element).map(|needed| {
                    if needed == "required" {
                        "Required"
                    } else {
                        "Optional"
                    }
                }))
            },
        )?;
        rows.row(
            ("Returns", "The data it gives back."),
            &elements(facts, iri, STORY_OUTPUT),
            Some(Part::Outputs),
            plain,
        )?;
        rows.mixed(
            (
                "Provided by",
                "Who or what supplies what this story needs.",
            ),
            facts.nodes(iri, STORY_PROVIDED_BY),
            plain,
        )?;
        rows.row(
            ("Provides", "The stories that rely on this one."),
            self.provides(),
            Some(Part::Dependencies),
            plain,
        )?;
        rows.row(
            (
                "Carried out by",
                "The workflows that do the work.",
            ),
            implementations(facts, iri)
                .into_iter()
                .filter(|node| facts.is_a(node, WORKFLOW)),
            None,
            plain,
        )?;
        rows.row(
            ("Also used in", "Other use cases that rely on it."),
            &self.story.use_cases[1..],
            Some(Part::Dependencies),
            plain,
        )?;
        Ok(rows)
    }

    fn inputs(&self, body: &mut String, route: &str) -> Result<()> {
        body.push_str("| Data element | Needed |\n| --- | --- |\n");
        let facts = self.site.facts;
        for input in facts.nodes(&self.story.object.iri, STORY_INPUT) {
            // An input that does not say it is mandatory is optional.
            let needed = facts
                .text(input, STORY_MANDATORY)
                .is_some_and(|value| matches!(value, "true" | "1"));
            writeln!(
                body,
                "| {} | {} |",
                self.site.names(element(facts, input), route),
                if needed { "Required" } else { "Optional" }
            )?;
        }
        body.push('\n');
        Ok(())
    }

    fn outputs(&self, body: &mut String, route: &str) -> Result<()> {
        body.push_str("| Data element | Description |\n| --- | --- |\n");
        let facts = self.site.facts;
        for output in facts.nodes(&self.story.object.iri, STORY_OUTPUT) {
            let element = element(facts, output);
            writeln!(
                body,
                "| {} | {} |",
                self.site.names(element, route),
                element.map_or_else(
                    || "—".to_owned(),
                    |element| self.site.summary(element)
                )
            )?;
        }
        body.push('\n');
        Ok(())
    }

    /// The stories this one provides something for.
    fn provides(&self) -> BTreeSet<&NamedNode> {
        self.site
            .facts
            .naming(STORY_PROVIDED_BY, &self.story.object.iri)
            .iter()
            .filter(|story| self.site.model.stories.contains_key(*story))
            .collect() // bounded: the stories.
    }

    fn dependencies(&self, body: &mut String, route: &str) -> Result<()> {
        let site = self.site;
        let providers = site.by_title(
            site.facts.nodes(&self.story.object.iri, STORY_PROVIDED_BY),
        );
        if !providers.is_empty() {
            body.push_str("### Provided by\n\n");
            for provider in providers {
                writeln!(body, "- {}", site.name(provider, route))?;
            }
            body.push('\n');
        }
        let provides = self.provides();
        if !provides.is_empty() {
            body.push_str("### Provides\n\n");
            stories(site, body, provides, route, None)?;
        }
        let others = &self.story.use_cases[1..];
        if !others.is_empty() {
            body.push_str("### Also used in\n\n");
            use_cases(site, body, others, route, |_| None)?;
        }
        Ok(())
    }

    /// The files that define the story, describe it or hold its query.
    fn files(&self) -> Vec<&NamedNode> {
        let (facts, iri) = (self.site.facts, &self.story.object.iri);
        facts
            .nodes(iri, DEFINED_IN)
            .chain(facts.nodes(iri, COMPANION))
            .chain(
                implementations(facts, iri)
                    .into_iter()
                    .flat_map(|node| facts.nodes(node, COMPANION)),
            )
            .collect() // bounded: one story's files.
    }

    fn query(&self, body: &mut String, route: &str) -> Result<()> {
        let many = self.queries.len() > 1;
        for (implementation, text) in &self.queries {
            if many {
                writeln!(
                    body,
                    "### {}\n",
                    cell(&self.site.facts.title(implementation))
                )?;
            }
            let flavor = self.site.names(
                self.site.facts.nodes(implementation, QUERY_FLAVOR),
                route,
            );
            if flavor != "—" {
                writeln!(body, "Written for {flavor}.\n")?;
            }
            body.push_str(&fenced("sparql", text));
            body.push('\n');
        }
        if self.queries.is_empty() {
            body.push_str("The query of this story was not found.\n\n");
        }
        Ok(())
    }
}
