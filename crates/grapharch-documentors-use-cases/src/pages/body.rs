//! The Markdown of each part of a use case.
use {
    super::{
        contents::{Contents, Stated, requirement},
        issues::Issues,
        kind::{Kind, Part},
        model::UseCase,
        object::{Object, ObjectBody},
        rail::Entry,
        site::{MAX_NAMED, Site, link},
        tables::{files, lifecycle, rows},
        text::cell,
        vocabulary::COMPANION,
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::{collections::BTreeMap, fmt::Write},
};

/// The pages of one use case.
pub(super) struct CaseBody<'a> {
    pub(super) site:     &'a Site<'a>,
    pub(super) case:     &'a UseCase,
    pub(super) contents: &'a Contents,
    /// The texts of the Markdown files that describe it, with their paths.
    // bounded: the files of one use case.
    pub(super) notes: &'a [(String, String)],
}

impl ObjectBody for CaseBody<'_> {
    fn object(&self) -> &Object { &self.case.object }

    fn site(&self) -> &Site<'_> { self.site }

    fn entry(&self, part: Part) -> Entry {
        let contents = self.contents;
        let count = match part {
            Part::Quality => {
                return Entry::always(part)
                    .noted(Some(self.tally().score().text()));
            },
            Part::Lifecycle => {
                return Entry::counted(part, contents.states.len()).noted(
                    contents
                        .states
                        .iter()
                        .find(|state| state.current)
                        .map(|state| self.site.facts.title(&state.iri)),
                );
            },
            Part::Outcomes => return self.section(part, Kind::Outcome),
            Part::Personas => return self.section(part, Kind::Persona),
            Part::Stories => return self.section(part, Kind::Story),
            Part::Scenarios => contents.scenarios.len(),
            Part::DataElements => {
                return self.section(part, Kind::DataElement);
            },
            Part::Workflows => contents.workflows.len(),
            Part::Datasets => contents.datasets.len(),
            // It also names the files, so it is never empty.
            Part::Ownership => {
                return Entry::counted(
                    part,
                    self.case.children.len() + contents.sets.len(),
                )
                .shown(true);
            },
            Part::Profiles => contents.profiles.len(),
            Part::Dependencies => self.surrounding(),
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
        let contents = self.contents;
        match part {
            Part::Lifecycle => lifecycle(self.site, body, &contents.states),
            Part::Outcomes => self.listed(body, Kind::Outcome, route),
            Part::Personas => self.listed(body, Kind::Persona, route),
            Part::Stories => self.listed(body, Kind::Story, route),
            Part::Scenarios => self.scenarios(body, route),
            Part::DataElements => {
                self.elements(body, route)?;
                self.elements_beneath(body, route)
            },
            Part::Workflows => {
                self.table(body, "Workflow", &contents.workflows, route)
            },
            Part::Datasets => {
                self.table(body, "Dataset", &contents.datasets, route)
            },
            Part::Ownership => self.ownership(body, route),
            Part::Profiles => self.profiles(body),
            Part::Dependencies => self.dependencies(body, route),
            Part::Quality => self.quality(body, route),
            _ => self.overview(body, route, issues),
        }
    }
}

impl CaseBody<'_> {
    /// The rail counts what the use case has itself. A section that has only
    /// what the use cases beneath it have counts none, and has a page.
    fn section(&self, part: Part, kind: Kind) -> Entry {
        let own = self.contents.things(self.case, kind).len();
        Entry::counted(part, own)
            .shown(self.site.beneath.has(&self.case.object.iri, kind))
    }

    /// Say that a list has nothing of the use case itself.
    fn none(body: &mut String) {
        body.push_str("This use case has none itself.\n\n");
    }

    /// One row per thing: its name, description and where it is stated.
    fn table(
        &self,
        body: &mut String,
        name: &str,
        things: &BTreeMap<NamedNode, Stated>,
        route: &str,
    ) -> Result<()> {
        writeln!(
            body,
            "| {name} | Description | Stories |\n| --- | --- | --- |"
        )?;
        rows(
            body,
            &self.site.by_title(things.keys()),
            |body, iri| {
                writeln!(
                    body,
                    "| {} | {} | {} |",
                    self.site.name(iri, route),
                    self.site.summary(iri),
                    self.site.names(&things[*iri].stories, route)
                )?;
                Ok(())
            },
        )
    }

    fn scenarios(&self, body: &mut String, route: &str) -> Result<()> {
        body.push_str("| Scenario | Story |\n| --- | --- |\n");
        rows(
            body,
            &self.contents.scenarios,
            |body, (story, scenario)| {
                writeln!(
                    body,
                    "| {} | {} |",
                    super::scenario::name(self.site, scenario),
                    self.site.name(story, route)
                )?;
                Ok(())
            },
        )
    }

    fn elements(&self, body: &mut String, route: &str) -> Result<()> {
        if self.contents.elements.is_empty() {
            Self::none(body);
            return Ok(());
        }
        body.push_str(
            "| Data element | Input of | Output of |\n| --- | --- | --- |\n",
        );
        let elements = self.site.by_title(self.contents.elements.keys());
        rows(body, &elements, |body, element| {
            let uses = &self.contents.elements[*element];
            writeln!(
                body,
                "| {}{} | {} | {} |",
                self.site.name(element, route),
                if uses.by_case {
                    " (stated by the use case)"
                } else {
                    ""
                },
                self.site.first_names(
                    uses.inputs.iter().map(|story| {
                        (
                            story,
                            requirement(self.site.facts, story, element),
                        )
                    }),
                    MAX_NAMED,
                    route
                ),
                self.site.names(&uses.outputs, route)
            )?;
            Ok(())
        })
    }

    /// The data elements that only use cases beneath this one have.
    fn elements_beneath(&self, body: &mut String, route: &str) -> Result<()> {
        let (site, kind) = (self.site, Kind::DataElement);
        if !site.beneath.has(&self.case.object.iri, kind) {
            return Ok(());
        }
        let found = self.found(kind);
        body.push_str("### From the use cases beneath it\n\n");
        if found.rows.is_empty() {
            writeln!(
                body,
                "They have {}. Each of them lists its own.\n",
                found.more
            )?;
            return Ok(());
        }
        body.push_str(
            "| Data element | Use case | Description |\n| --- | --- | --- |\n",
        );
        rows(body, &found.rows, |body, row| {
            writeln!(
                body,
                "| {} | {} | {} |",
                site.name(row.thing, route),
                self.owners(row, route),
                site.summary(row.thing)
            )?;
            Ok(())
        })?;
        if found.more > 0 {
            writeln!(
                body,
                "{} more are not listed here. Each use case lists its own.\n",
                found.more
            )?;
        }
        Ok(())
    }

    fn ownership(&self, body: &mut String, route: &str) -> Result<()> {
        let mut path = vec![link("Use cases", route, &self.site.root)]; // bounded: the depth of the tree.
        path.extend(
            self.site
                .model
                .ancestors(self.case)
                .into_iter()
                .map(|case| {
                    link(&case.object.title, route, &case.object.route)
                }),
        );
        path.push(format!("**{}**", cell(&self.case.object.title)));
        writeln!(body, "### Path\n\n{}\n", path.join(" › "))?;
        if !self.case.children.is_empty() {
            body.push_str(
                "### Use cases it consists of\n\n| Use case | Stereotype | \
                 Stories |\n| --- | --- | ---: |\n",
            );
            rows(body, &self.case.children, |body, iri| {
                if let Some(child) = self.site.model.cases.get(iri) {
                    writeln!(
                        body,
                        "| {} | {} | {} |",
                        link(&child.object.title, route, &child.object.route),
                        child
                            .object
                            .badge
                            .as_deref()
                            .map_or_else(|| "—".to_owned(), cell),
                        child.stories.len()
                    )?;
                }
                Ok(())
            })?;
        }
        if !self.contents.sets.is_empty() {
            body.push_str("### Concept sets it owns\n\n");
            for set in &self.contents.sets {
                writeln!(body, "- {}", self.site.name(set, route))?;
            }
            body.push('\n');
        }
        body.push_str("### Files\n\n");
        files(
            self.site,
            body,
            self.contents
                .defined_in
                .iter()
                .chain(self.site.facts.nodes(&self.case.object.iri, COMPANION)),
        )
    }

    fn profiles(&self, body: &mut String) -> Result<()> {
        for profile in &self.contents.profiles {
            writeln!(
                body,
                "- [{}]({})",
                cell(&self.site.facts.title(profile)),
                profile.as_str()
            )?;
        }
        Ok(())
    }
}
