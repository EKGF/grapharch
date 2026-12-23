//! The parts of a story.
use {
    super::{
        contents::{element, implementations, outcomes, states},
        issues::Issues,
        kind::{Kind, Part},
        model::Story,
        object::{Object, ObjectBody},
        quality::Quality,
        rail::Entry,
        scenario::Scenarios,
        site::Site,
        tables::{
            description,
            embed,
            facts,
            files,
            lifecycle,
            quality,
            status,
            stories,
            things,
            use_cases,
        },
        text::{cell, fenced},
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
            STORY_STEREOTYPE,
            WORKFLOW,
        },
    },
    anyhow::Result,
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
            Part::Lifecycle => {
                lifecycle(site, body, &states(site.facts, iri), "story")
            },
            Part::Personas => {
                body.push_str("Who this story is for.\n\n");
                let personas = site.facts.nodes(iri, STORY_PERSONA);
                things(site, body, Kind::Persona, personas, route)
            },
            Part::Outcomes => {
                body.push_str("What this story contributes to.\n\n");
                let outcomes = outcomes(site.facts, iri);
                things(site, body, Kind::Outcome, outcomes, route)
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
        description(
            site,
            &self.story.object,
            body,
            source,
            route,
            issues,
        )?;
        let named =
            |property| site.names(site.facts.nodes(iri, property), route);
        let workflows = implementations(site.facts, iri)
            .into_iter()
            .filter(|node| site.facts.is_a(node, WORKFLOW));
        facts(body, [
            (
                "Part of",
                site.names(&self.story.object.home, route),
            ),
            ("Persona", named(STORY_PERSONA)),
            (
                "Outcome",
                site.names(outcomes(site.facts, iri), route),
            ),
            ("Provided by", named(STORY_PROVIDED_BY)),
            ("Carried out by", site.names(workflows, route)),
            ("Status", status(site, iri)),
            ("Kind", named(STORY_STEREOTYPE)),
            (
                "Also used in",
                site.names(&self.story.use_cases[1..], route),
            ),
        ])?;
        for (path, text) in &self.notes {
            embed(site, body, iri, text, Some(path), route, issues)?;
        }
        Ok(())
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
                if needed { "Yes" } else { "Optional" }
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
            stories(site, body, provides, route)?;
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
