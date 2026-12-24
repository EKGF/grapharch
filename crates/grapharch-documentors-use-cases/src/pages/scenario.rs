//! The scenarios of a story: what it returns or changes, given a dataset
//! and a request.
use {
    super::{
        site::Site,
        text::{cell, code},
        vocabulary::{
            DATA_ELEMENT_VALUE,
            GIVEN,
            HAS_SCENARIO,
            NAMED_DATA_ELEMENT,
            SCENARIO_DATASET,
            THEN,
            VALUE,
            WHEN,
        },
    },
    anyhow::Result,
    oxrdf::{NamedNode, Term},
    std::fmt::Write,
};

/// Example results of one scenario that are shown; the rest are counted.
const MAX_RESULTS: usize = 50;

/// The scenarios of one story, for the page at `route`.
pub(super) struct Scenarios<'a> {
    pub(super) site:  &'a Site<'a>,
    pub(super) story: &'a NamedNode,
    pub(super) route: &'a str,
}

impl Scenarios<'_> {
    pub(super) fn write(&self, body: &mut String) -> Result<()> {
        let facts = self.site.facts;
        for scenario in facts.nodes(self.story, HAS_SCENARIO) {
            writeln!(body, "### {}\n", name(self.site, scenario))?;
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
        let route = self.route;
        let mut parts: Vec<String> = facts
            .nodes(state, SCENARIO_DATASET)
            .map(|dataset| {
                format!("the dataset {}", self.site.name(dataset, route))
            })
            .collect(); // bounded: MAX_RESULTS and one state's datasets.
        let values: Vec<&NamedNode> =
            facts.nodes(state, DATA_ELEMENT_VALUE).collect(); // bounded: one state's facts.
        for value in values.iter().take(MAX_RESULTS) {
            let name = facts
                .nodes(value, NAMED_DATA_ELEMENT)
                .next()
                .map(|element| self.site.name(element, route));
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
}

/// What a scenario is called: its label, or the start of its description.
pub(super) fn name(site: &Site<'_>, scenario: &NamedNode) -> String {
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
