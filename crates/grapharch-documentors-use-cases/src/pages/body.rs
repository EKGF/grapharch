//! The Markdown of each part of a use case.
use {
    super::{
        beneath::Found,
        contents::{
            Contents,
            ElementUse,
            Stated,
            contribution,
            outcomes,
            requirement,
        },
        issues::Issues,
        kind::{Kind, Part},
        model::UseCase,
        object::{Object, ObjectBody},
        quality::Quality,
        rail::Entry,
        relations::{Note, Relations},
        site::{MAX_NAMED, Site, link},
        tables::{
            Stereotypes,
            description,
            embed,
            files,
            lifecycle,
            quality,
            rows,
            status,
            undescribed,
            use_cases,
        },
        text::cell,
        tree::Neighborhood,
        vocabulary::{COMPANION, FILE_PATH, HAS_SCENARIO, STORY_PERSONA},
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::{collections::BTreeMap, fmt::Write},
};

/// Stories named beneath one thing of a row.
const FEW: usize = 3;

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
            Part::Outcomes => return self.listed(part, Kind::Outcome),
            Part::Personas => return self.listed(part, Kind::Persona),
            Part::Stories => return self.listed(part, Kind::Story),
            Part::Scenarios => contents.scenarios.len(),
            Part::DataElements => {
                return self.listed(part, Kind::DataElement);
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
            Part::Lifecycle => lifecycle(self.site, body, &contents.states),
            Part::Outcomes => {
                self.table(body, "Outcome", &contents.outcomes, route)?;
                self.beneath(body, Kind::Outcome, route)
            },
            Part::Personas => {
                self.table(body, "Persona", &contents.personas, route)?;
                self.beneath(body, Kind::Persona, route)
            },
            Part::Stories => {
                self.stories(body, route)?;
                self.beneath(body, Kind::Story, route)
            },
            Part::Scenarios => self.scenarios(body, route),
            Part::DataElements => {
                self.elements(body, route)?;
                self.beneath(body, Kind::DataElement, route)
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
        undescribed(self.site, &self.case.object, body)?;
        let tree = Neighborhood::new(self.site.model, self.case);
        let rows = self.relations()?;
        if !tree.is_empty() {
            body.push_str("### Place among the use cases\n\n");
            body.push_str(&tree.markdown(self.site.apart(Kind::UseCase))?);
        }
        if self.case.parent.is_none() {
            writeln!(
                body,
                "A use case at the top of the tree. See [all use cases]({}).\n",
                super::routes::relative(
                    route,
                    &format!("{}index.md", self.site.root)
                )
            )?;
        }
        if !tree.is_empty() && !rows.is_empty() {
            body.push_str("### What belongs to it\n\n");
        }
        rows.write(body)?;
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

    /// What the use case has to do with others.
    fn relations(&self) -> Result<Relations<'_>> {
        let (site, contents) = (self.site, self.contents);
        let iri = &self.case.object.iri;
        let mut rows = Relations::new(site, &self.case.object);
        let plain = |_: &NamedNode| Note::default();
        rows.row(
            (
                "Part of",
                "The larger use case that this one belongs to.",
            ),
            &self.case.parent,
            None,
            plain,
        )?;
        rows.row(
            (
                "Also part of",
                "Other use cases that it says it belongs to.",
            ),
            &self.case.also_in,
            None,
            plain,
        )?;
        rows.row(
            (
                "Consists of",
                "The smaller use cases that make it up.",
            ),
            &self.case.children,
            Some(Part::Ownership),
            plain,
        )?;
        rows.row(
            ("Aims for", "The outcomes it is meant to achieve."),
            contents.outcomes.keys(),
            Some(Part::Outcomes),
            |outcome| {
                Note::why(
                    contribution(site.facts, outcome, iri)
                        .map(super::text::summary)
                        .or_else(|| self.through(&contents.outcomes[outcome])),
                )
            },
        )?;
        rows.row(
            (
                "Involves",
                "The personas it is for, or who take part in it.",
            ),
            contents.personas.keys(),
            Some(Part::Personas),
            |persona| Note::why(self.through(&contents.personas[persona])),
        )?;
        rows.row(
            ("Has stories", "What those personas can do in it."),
            &self.case.stories,
            Some(Part::Stories),
            plain,
        )?;
        rows.row(
            (
                "Works with",
                "The data its stories take or return.",
            ),
            contents.elements.keys(),
            Some(Part::DataElements),
            |element| {
                Note::why(self.used_by(element, &contents.elements[element]))
            },
        )?;
        rows.row(
            ("Uses", "Other use cases that it relies on."),
            &contents.uses,
            Some(Part::Dependencies),
            plain,
        )?;
        rows.row(
            ("Used by", "Other use cases that rely on it."),
            &contents.used_by,
            Some(Part::Dependencies),
            plain,
        )?;
        Ok(rows)
    }

    /// The stories through which the use case has a thing.
    fn through(&self, stated: &Stated) -> Option<String> {
        (!stated.stories.is_empty()).then(|| {
            format!(
                "Through {}",
                self.site.first_names(
                    stated.stories.iter().map(|story| (story, None)),
                    FEW,
                    &self.case.object.route
                )
            )
        })
    }

    /// The stories that take a data element, and that return it.
    fn used_by(
        &self,
        element: &NamedNode,
        uses: &ElementUse,
    ) -> Option<String> {
        let (site, route) = (self.site, &self.case.object.route);
        let inputs = uses
            .inputs
            .iter()
            .map(|story| (story, requirement(site.facts, story, element)));
        let outputs = uses.outputs.iter().map(|story| (story, None));
        let said: Vec<String> = [
            (!uses.inputs.is_empty()).then(|| {
                format!(
                    "Input of {}",
                    site.first_names(inputs, FEW, route)
                )
            }),
            (!uses.outputs.is_empty()).then(|| {
                format!(
                    "Output of {}",
                    site.first_names(outputs, FEW, route)
                )
            }),
        ]
        .into_iter()
        .flatten()
        .collect(); // bounded: two texts.
        (!said.is_empty()).then(|| said.join(" · "))
    }

    /// The rail counts what the use case has itself. A section that has only
    /// what the use cases beneath it have counts none, and has a page.
    fn listed(&self, part: Part, kind: Kind) -> Entry {
        let own = self.contents.things(self.case, kind).len();
        Entry::counted(part, own)
            .shown(self.site.beneath.has(&self.case.object.iri, kind))
    }

    fn found(&self, kind: Kind) -> Found<'_> {
        let own = self.contents.things(self.case, kind).into_iter().collect(); // bounded: one use case's facts.
        let facts = self.site.facts;
        self.site
            .beneath
            .of(&self.case.object.iri, kind, &own, |thing| {
                if kind == Kind::Story {
                    // bounded: MAX_NAMED.
                    facts.nodes(thing, STORY_PERSONA).take(MAX_NAMED).collect()
                } else {
                    Vec::new()
                }
            })
    }

    /// What the use cases beneath this one have of `kind`, and which.
    fn beneath(
        &self,
        body: &mut String,
        kind: Kind,
        route: &str,
    ) -> Result<()> {
        let site = self.site;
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
        let column =
            Stereotypes::of(site, kind, found.rows.iter().map(|row| row.thing));
        let (name, says) = match kind {
            Kind::Story => ("Story", "Persona"),
            Kind::Outcome => ("Outcome", "Description"),
            Kind::Persona => ("Persona", "Description"),
            _ => ("Data element", "Description"),
        };
        writeln!(
            body,
            "| {name} | Use case |{} {says} |\n| --- | --- |{} --- |",
            column.heading(),
            column.rule()
        )?;
        rows(body, &found.rows, |body, row| {
            let iri = row.thing;
            let mut cases = site.names(row.owners.iter().copied(), route);
            if row.others > 0 {
                write!(cases, " and {} more", row.others)?;
            }
            writeln!(
                body,
                "| {} | {cases} |{} {} |",
                site.name(iri, route),
                column.cell(site, iri),
                if kind == Kind::Story {
                    site.names(site.facts.nodes(iri, STORY_PERSONA), route)
                } else {
                    site.summary(iri)
                }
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
        if things.is_empty() {
            Self::none(body);
            return Ok(());
        }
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
                    self.site.names(&stated.stories, route)
                )?;
                Ok(())
            },
        )
    }

    fn stories(&self, body: &mut String, route: &str) -> Result<()> {
        let site = self.site;
        if self.case.stories.is_empty() {
            Self::none(body);
            return Ok(());
        }
        let column =
            Stereotypes::of(site, Kind::Story, self.case.stories.iter());
        writeln!(
            body,
            "| Story |{} Persona | Outcome | Status | Scenarios |\n| --- |{} \
             --- | --- | --- | ---: |",
            column.heading(),
            column.rule()
        )?;
        rows(body, &self.case.stories, |body, story| {
            writeln!(
                body,
                "| {} |{} {} | {} | {} | {} |",
                site.name(story, route),
                column.cell(site, story),
                site.names(site.facts.nodes(story, STORY_PERSONA), route),
                site.names(outcomes(site.facts, story), route),
                status(site, story),
                site.facts.nodes(story, HAS_SCENARIO).count()
            )?;
            Ok(())
        })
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
