//! The Markdown of each part of a use case.
use {
    super::{
        contents::{Contents, Stated, outcomes},
        issues::Issues,
        kind::{Kind, Part},
        model::UseCase,
        object::{Object, ObjectBody},
        quality::Quality,
        rail::Entry,
        site::{Site, link},
        tables::{
            Stereotypes,
            description,
            embed,
            files,
            lifecycle,
            quality,
            rows,
            status,
            use_cases,
        },
        text::cell,
        tree::Neighborhood,
        vocabulary::{COMPANION, FILE_PATH, HAS_SCENARIO, STORY_PERSONA},
    },
    anyhow::Result,
    grapharch_core::content_blocks::Boundary,
    oxrdf::NamedNode,
    std::{collections::BTreeMap, fmt::Write},
};

/// The pages of one use case.
pub(super) struct CaseBody<'a> {
    pub(super) site:     &'a Site<'a>,
    pub(super) case:     &'a UseCase,
    pub(super) contents: &'a Contents,
    pub(super) quality:  &'a Quality,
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
                return Entry::always(part).noted(Some(self.quality.summary()));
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
            Part::Outcomes => contents.outcomes.len(),
            Part::Personas => contents.personas.len(),
            Part::Stories => self.case.stories.len(),
            Part::Scenarios => contents.scenarios.len(),
            Part::DataElements => contents.elements.len(),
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
            Part::Dependencies => contents.uses.len() + contents.used_by.len(),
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
            Part::Lifecycle => {
                lifecycle(self.site, body, &contents.states, "use case")
            },
            Part::Outcomes => {
                body.push_str(
                    "What this use case, or one of its stories, is meant to \
                     achieve.\n\n",
                );
                self.table(body, "Outcome", &contents.outcomes, route)
            },
            Part::Personas => {
                body.push_str(
                    "Who this use case, or one of its stories, is for.\n\n",
                );
                self.table(body, "Persona", &contents.personas, route)
            },
            Part::Stories => self.stories(body, route),
            Part::Scenarios => self.scenarios(body, route),
            Part::DataElements => self.elements(body, route),
            Part::Workflows => {
                body.push_str(
                    "Workflows of this use case and of its stories.\n\n",
                );
                self.table(body, "Workflow", &contents.workflows, route)
            },
            Part::Datasets => {
                body.push_str(
                    "Datasets used in this use case or given in a scenario of \
                     one of its stories.\n\n",
                );
                self.table(body, "Dataset", &contents.datasets, route)
            },
            Part::Ownership => self.ownership(body, route),
            Part::Profiles => self.profiles(body),
            Part::Dependencies => self.dependencies(body, route),
            Part::Quality => {
                quality(
                    self.site,
                    body,
                    self.quality,
                    "The use case",
                    route,
                )
            },
            _ => self.overview(body, route, issues),
        }
    }
}

impl CaseBody<'_> {
    fn overview(
        &self,
        body: &mut String,
        route: &str,
        issues: &mut Issues,
    ) -> Result<()> {
        let source = self
            .contents
            .defined_in
            .first()
            .and_then(|file| self.site.facts.text(file, FILE_PATH));
        description(
            self.site,
            &self.case.object,
            body,
            source,
            route,
            issues,
        )?;
        let tree = Neighborhood::new(self.site.model, self.case);
        if !tree.is_empty() {
            body.push_str("### Place among the use cases\n\n");
            body.push_str(&tree.markdown()?);
        }
        self.part_of(body, route)?;
        for (path, text) in self.notes {
            embed(
                self.site,
                body,
                &self.case.object.iri,
                text,
                Some(path),
                route,
                issues,
            )?;
        }
        Ok(())
    }

    /// The parent and its stereotype.
    fn part_of(&self, body: &mut String, route: &str) -> Result<()> {
        let parent = self
            .case
            .parent
            .as_ref()
            .and_then(|iri| self.site.model.cases.get(iri));
        match parent {
            Some(parent) => {
                body.push_str(&Boundary::Badges.markdown()?);
                write!(
                    body,
                    "**Part of** {}",
                    link(&parent.object.title, route, &parent.object.route)
                )?;
                if let Some(stereotype) = &parent.object.badge {
                    write!(body, " {}", super::text::code(stereotype))?;
                }
                if !self.case.also_in.is_empty() {
                    write!(
                        body,
                        ", and also of {}",
                        self.site.names(&self.case.also_in, route)
                    )?;
                }
                body.push_str("\n\n");
                body.push_str(&Boundary::End.markdown()?);
            },
            None => {
                writeln!(
                    body,
                    "A use case at the top of the tree. See [all use \
                     cases]({}).\n",
                    super::routes::relative(route, "uc/index.md")
                )?;
            },
        }
        Ok(())
    }

    /// One row per thing: its name, description and where it is stated.
    fn table(
        &self,
        body: &mut String,
        name: &str,
        things: &BTreeMap<NamedNode, Stated>,
        route: &str,
    ) -> Result<()> {
        let kind = if name == "Outcome" {
            Kind::Outcome
        } else {
            Kind::Persona
        };
        let column = Stereotypes::of(self.site, kind, things.keys());
        writeln!(
            body,
            "| {name} |{} Description | Stories |\n| --- |{} --- | --- |",
            column.heading(),
            column.rule()
        )?;
        rows(
            body,
            &self.site.by_title(things.keys()),
            |body, iri| {
                let stated = &things[*iri];
                writeln!(
                    body,
                    "| {} |{} {} | {} |",
                    self.site.name(iri, route),
                    column.cell(self.site, iri),
                    self.site.summary(iri),
                    if stated.by_case && stated.stories.is_empty() {
                        "The use case itself".to_owned()
                    } else {
                        self.site.names(&stated.stories, route)
                    }
                )?;
                Ok(())
            },
        )
    }

    fn stories(&self, body: &mut String, route: &str) -> Result<()> {
        let site = self.site;
        body.push_str(
            "| Story | Persona | Outcome | Status | Scenarios |\n| --- | --- \
             | --- | --- | ---: |\n",
        );
        rows(body, &self.case.stories, |body, story| {
            writeln!(
                body,
                "| {} | {} | {} | {} | {} |",
                site.name(story, route),
                site.names(site.facts.nodes(story, STORY_PERSONA), route),
                site.names(outcomes(site.facts, story), route),
                status(site, story),
                site.facts.nodes(story, HAS_SCENARIO).count()
            )?;
            Ok(())
        })
    }

    fn scenarios(&self, body: &mut String, route: &str) -> Result<()> {
        body.push_str(
            "Examples that say what a story returns or changes, given a \
             dataset and a request. Each story's page shows them in \
             full.\n\n| Scenario | Story |\n| --- | --- |\n",
        );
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
                self.site.names(&uses.inputs, route),
                self.site.names(&uses.outputs, route)
            )?;
            Ok(())
        })
    }

    fn ownership(&self, body: &mut String, route: &str) -> Result<()> {
        let mut path = vec![link("Use cases", route, super::routes::ROOT)]; // bounded: the depth of the tree.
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
        body.push_str("Profiles and standards this use case conforms to.\n\n");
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

    fn dependencies(&self, body: &mut String, route: &str) -> Result<()> {
        for (title, dependencies) in [
            ("Uses", &self.contents.uses),
            ("Used by", &self.contents.used_by),
        ] {
            if dependencies.is_empty() {
                continue;
            }
            writeln!(body, "### {title}\n")?;
            use_cases(self.site, body, dependencies, route, |_| None)?;
        }
        Ok(())
    }
}
