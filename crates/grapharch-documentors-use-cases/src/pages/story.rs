//! The page of one story.
use {
    super::{
        body::{embed, files, heading, queries, status},
        contents::{element, implementations, outcomes},
        issues::Issues,
        model::Story,
        site::Site,
        text::{cell, code, fenced},
        vocabulary::{
            COMPANION,
            CONCEPT,
            CONCEPT_VALUE,
            DEFINED_IN,
            GIVEN,
            HAS_SCENARIO,
            KEY,
            MANDATORY,
            OPTIONAL,
            QUERY_FLAVOR,
            SCENARIO_DATASET,
            STORY_IN_CONCEPT,
            STORY_INPUT,
            STORY_OUT_CONCEPT,
            STORY_OUTPUT,
            STORY_PERSONA,
            STORY_PROVIDED_BY,
            STORY_STEREOTYPE,
            THEN,
            VALUE,
            WHEN,
        },
    },
    anyhow::Result,
    grapharch_core::plain_text::PlainText,
    oxrdf::{NamedNode, Term},
    std::fmt::Write,
};

/// Example results of one scenario that are shown; the rest are counted.
const MAX_RESULTS: usize = 50;

pub(super) struct StoryBody<'a> {
    pub(super) site:    &'a Site<'a>,
    pub(super) story:   &'a Story,
    /// Query texts by implementation.
    // bounded: one story's implementations.
    pub(super) queries: &'a [(NamedNode, String)],
    // bounded: one story's files.
    pub(super) notes:   &'a [(String, String)],
}

impl StoryBody<'_> {
    pub(super) fn markdown(&self, issues: &mut Issues) -> Result<String> {
        let Self { site, story, .. } = self;
        let (facts, iri, route) = (site.facts, &story.iri, &story.route);
        let mut body = heading(site, &site.model.cases[&story.use_case]);
        writeln!(body, "## {}\n", cell(&story.title))?;
        if let Some(text) = facts.markdown(iri) {
            let source = facts.nodes(iri, DEFINED_IN).find_map(|file| {
                facts.text(file, super::vocabulary::FILE_PATH)
            });
            embed(site, &mut body, iri, text, source, route, issues)?;
        } else if let Some(text) = facts.description(iri) {
            writeln!(body, "{}\n", PlainText::new(text).prose())?;
        }
        for (label, value) in [
            (
                "Persona",
                site.names(facts.nodes(iri, STORY_PERSONA), route),
            ),
            ("Outcome", site.names(outcomes(facts, iri), route)),
            ("Status", status(site, iri)),
            (
                "Kind",
                site.names(facts.nodes(iri, STORY_STEREOTYPE), route),
            ),
            (
                "Also used in",
                site.names(&story.use_cases[1..], route),
            ),
        ] {
            if value != "—" {
                writeln!(body, "- **{label}** {value}")?;
            }
        }
        body.push('\n');
        self.parameters(&mut body, "Inputs", STORY_INPUT, STORY_IN_CONCEPT)?;
        self.parameters(
            &mut body,
            "Outputs",
            STORY_OUTPUT,
            STORY_OUT_CONCEPT,
        )?;
        self.scenarios(&mut body)?;
        self.query(&mut body)?;
        for (path, text) in self.notes {
            embed(
                site,
                &mut body,
                iri,
                text,
                Some(path),
                route,
                issues,
            )?;
        }
        body.push_str("### Files\n\n");
        files(
            site,
            &mut body,
            facts
                .nodes(iri, DEFINED_IN)
                .chain(facts.nodes(iri, COMPANION))
                .chain(
                    implementations(facts, iri)
                        .into_iter()
                        .flat_map(|node| facts.nodes(node, COMPANION)),
                ),
        )?;
        Ok(body)
    }

    fn parameters(
        &self,
        body: &mut String,
        title: &str,
        property: &str,
        concepts: &str,
    ) -> Result<()> {
        let (facts, route) = (self.site.facts, &self.story.route);
        let parameters: Vec<&NamedNode> =
            facts.nodes(&self.story.iri, property).collect(); // bounded: one story's facts.
        let direct: Vec<&NamedNode> =
            facts.nodes(&self.story.iri, concepts).collect(); // bounded: one story's facts.
        if parameters.is_empty() && direct.is_empty() {
            return Ok(());
        }
        writeln!(
            body,
            "### {title}\n\n| Data element | Needed | Provided by |\n| --- | \
             --- | --- |"
        )?;
        for parameter in parameters {
            let needed = if facts.is_a(parameter, MANDATORY) {
                "Yes"
            } else if facts.is_a(parameter, OPTIONAL) {
                "Optional"
            } else {
                "—"
            };
            writeln!(
                body,
                "| {} | {needed} | {} |",
                element(facts, parameter).map_or_else(
                    || "—".to_owned(),
                    |element| self.site.name(element, route)
                ),
                self.site
                    .names(facts.nodes(parameter, STORY_PROVIDED_BY), route)
            )?;
        }
        for concept in direct {
            writeln!(
                body,
                "| {} | — | — |",
                self.site.name(concept, route)
            )?;
        }
        body.push('\n');
        Ok(())
    }

    fn scenarios(&self, body: &mut String) -> Result<()> {
        let facts = self.site.facts;
        for scenario in facts.nodes(&self.story.iri, HAS_SCENARIO) {
            writeln!(
                body,
                "### Scenario: {}\n",
                scenario_name(self.site, scenario)
            )?;
            for (title, property) in
                [("Given", GIVEN), ("When", WHEN), ("Then", THEN)]
            {
                let states: Vec<&NamedNode> =
                    facts.nodes(scenario, property).collect(); // bounded: one scenario's facts.
                if states.is_empty() {
                    continue;
                }
                writeln!(body, "**{title}**\n")?;
                for state in states.iter().take(MAX_RESULTS) {
                    writeln!(body, "- {}", self.state(state))?;
                }
                if states.len() > MAX_RESULTS {
                    writeln!(
                        body,
                        "- {} more, in the story's files",
                        states.len() - MAX_RESULTS
                    )?;
                }
                body.push('\n');
            }
        }
        Ok(())
    }

    /// One given state, request or expected result.
    fn state(&self, state: &NamedNode) -> String {
        let facts = self.site.facts;
        let route = &self.story.route;
        let mut parts: Vec<String> = facts
            .nodes(state, SCENARIO_DATASET)
            .map(|dataset| {
                format!("the dataset {}", self.site.name(dataset, route))
            })
            .collect(); // bounded: MAX_RESULTS and one state's datasets.
        let values: Vec<&NamedNode> =
            facts.nodes(state, CONCEPT_VALUE).collect(); // bounded: one state's facts.
        for value in values.iter().take(MAX_RESULTS) {
            let name = facts
                .nodes(value, CONCEPT)
                .next()
                .map(|concept| self.site.name(concept, route))
                .or_else(|| facts.text(value, KEY).map(code));
            let given = facts.terms(value, VALUE).iter().map(|term| {
                match term {
                    Term::NamedNode(iri) => {
                        facts.label(iri).map_or_else(
                            || code(iri.as_str()),
                            |label| {
                                format!(
                                    "{} ({})",
                                    cell(label),
                                    code(iri.as_str())
                                )
                            },
                        )
                    },
                    Term::Literal(value) => code(value.value()),
                    other => code(&other.to_string()),
                }
            });
            let given = given.collect::<Vec<_>>().join(", "); // bounded: one value's facts.
            parts.push(match (name, given.is_empty()) {
                (Some(name), false) => format!("{name} is {given}"),
                (Some(name), true) => name,
                (None, _) => given,
            });
        }
        if values.len() > MAX_RESULTS {
            parts.push(format!(
                "{} more values",
                values.len() - MAX_RESULTS
            ));
        }
        if parts.is_empty() {
            "the story is requested".to_owned()
        } else {
            parts.join("; ")
        }
    }

    fn query(&self, body: &mut String) -> Result<()> {
        let many = self.queries.len() > 1;
        for (implementation, text) in self.queries {
            body.push_str("### Query");
            if many {
                write!(
                    body,
                    ": {}",
                    cell(&self.site.facts.title(implementation))
                )?;
            }
            body.push_str("\n\n");
            let flavor = self.site.names(
                self.site.facts.nodes(implementation, QUERY_FLAVOR),
                &self.story.route,
            );
            if flavor != "—" {
                writeln!(body, "Written for {flavor}.\n")?;
            }
            body.push_str(&fenced("sparql", text));
            body.push('\n');
        }
        if self.queries.is_empty() &&
            queries(self.site, &self.story.iri).next().is_none() &&
            !implementations(self.site.facts, &self.story.iri).is_empty()
        {
            body.push_str(
                "### Query\n\nThe query of this story was not found.\n\n",
            );
        }
        Ok(())
    }
}

/// What a scenario is called: its label, or the start of its description.
pub(super) fn scenario_name(site: &Site<'_>, scenario: &NamedNode) -> String {
    let facts = site.facts;
    facts
        .label(scenario)
        .or_else(|| facts.markdown(scenario))
        .or_else(|| facts.description(scenario))
        .map_or_else(
            || "without a name".to_owned(),
            |text| super::text::summary(&super::text::dedented(text)),
        )
}
