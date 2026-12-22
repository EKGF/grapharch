//! The Markdown of each part of a use case.
use {
    super::{
        contents::{
            Contents,
            Stated,
            current_states,
            implementations,
            outcomes,
        },
        issues::{Issues, Problem},
        model::{Model, UseCase},
        part::Part,
        quality::Quality,
        site::{Site, link},
        text::cell,
        tree::Neighborhood,
        vocabulary::{COMPANION, HAS_SCENARIO, STORY_PERSONA},
    },
    anyhow::Result,
    grapharch_core::content_blocks::Boundary,
    oxrdf::NamedNode,
    std::fmt::Write,
};

/// Rows of the longest table; it counts the others.
const MAX_ROWS: usize = 2000;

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

impl CaseBody<'_> {
    /// The body of `part`'s page.
    pub(super) fn part(
        &self,
        part: Part,
        issues: &mut Issues,
    ) -> Result<String> {
        let route = part.route(self.case);
        let mut body = heading(self.site, self.case);
        writeln!(body, "## {}\n", part.label())?;
        match part {
            Part::Overview => self.overview(&mut body, issues)?,
            Part::Lifecycle => self.lifecycle(&mut body)?,
            Part::Outcomes => self.outcomes(&mut body, &route)?,
            Part::Personas => self.personas(&mut body, &route)?,
            Part::Stories => self.stories(&mut body, &route)?,
            Part::Scenarios => self.scenarios(&mut body, &route)?,
            Part::DataElements => self.elements(&mut body, &route)?,
            Part::Workflows => {
                body.push_str(
                    "Workflows of this use case and of its stories.\n\n",
                );
                self.table(
                    &mut body,
                    "Workflow",
                    self.contents.workflows.iter(),
                    &route,
                )?;
            },
            Part::Datasets => {
                body.push_str(
                    "Datasets used in this use case or given in a scenario of \
                     one of its stories.\n\n",
                );
                self.table(
                    &mut body,
                    "Dataset",
                    self.contents.datasets.iter(),
                    &route,
                )?;
            },
            Part::Ownership => self.ownership(&mut body, &route)?,
            Part::Profiles => self.profiles(&mut body)?,
            Part::Dependencies => self.dependencies(&mut body, &route)?,
            Part::Quality => self.quality(&mut body, &route)?,
        }
        Ok(body)
    }

    fn overview(&self, body: &mut String, issues: &mut Issues) -> Result<()> {
        let route = &self.case.route;
        let iri = &self.case.iri;
        let source = self.contents.defined_in.first().and_then(|file| {
            self.site.facts.text(file, super::vocabulary::FILE_PATH)
        });
        if let Some(text) = self.site.facts.markdown(iri) {
            embed(self.site, body, iri, text, source, route, issues)?;
        } else if let Some(text) = self.site.facts.description(iri) {
            writeln!(
                body,
                "{}\n",
                grapharch_core::plain_text::PlainText::new(text).prose()
            )?;
        } else if self.site.facts.subtitle(iri).is_none() {
            body.push_str("This use case is not described.\n\n");
        }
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
                iri,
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
                    link(&parent.title, route, &parent.route)
                )?;
                if let Some(stereotype) = &parent.stereotype {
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

    fn lifecycle(&self, body: &mut String) -> Result<()> {
        body.push_str(
            "The states of this use case's lifecycle, in order. The current \
             state is the one the repository states.\n\n",
        );
        for state in &self.contents.states {
            let title = cell(&self.site.facts.title(&state.iri));
            if state.current {
                writeln!(body, "1. **{title}** (current state)")?;
            } else {
                writeln!(body, "1. {title}")?;
            }
        }
        Ok(())
    }

    fn outcomes(&self, body: &mut String, route: &str) -> Result<()> {
        let site = self.site;
        for (outcome, stated) in &self.contents.outcomes {
            writeln!(body, "### {}\n", cell(&site.facts.title(outcome)))?;
            if let Some(text) = site.facts.description(outcome) {
                writeln!(
                    body,
                    "{}\n",
                    grapharch_core::plain_text::PlainText::new(text).prose()
                )?;
            }
            body.push_str(
                match (stated.by_case, stated.stories.is_empty()) {
                    (true, true) => {
                        "Stated by the use case. None of its stories \
                         contributes to it.\n\n"
                    },
                    (true, false) => {
                        "Stated by the use case and by the stories that \
                         contribute to it.\n\n"
                    },
                    (false, _) => {
                        "Stated by the stories that contribute to it.\n\n"
                    },
                },
            );
            if stated.stories.is_empty() {
                continue;
            }
            body.push_str(
                "| Story | Persona | Data elements | Status |\n| --- | --- | \
                 --- | --- |\n",
            );
            rows(body, &stated.stories, |body, story| {
                let elements = self
                    .contents
                    .elements
                    .iter()
                    .filter(|(_, uses)| {
                        uses.inputs.contains(story) ||
                            uses.outputs.contains(story)
                    })
                    .map(|(element, _)| element);
                writeln!(
                    body,
                    "| {} | {} | {} | {} |",
                    site.name(story, route),
                    site.names(site.facts.nodes(story, STORY_PERSONA), route),
                    site.names(elements, route),
                    status(site, story)
                )?;
                Ok(())
            })?;
        }
        Ok(())
    }

    fn personas(&self, body: &mut String, route: &str) -> Result<()> {
        body.push_str("Who this use case, or one of its stories, is for.\n\n");
        self.table(
            body,
            "Persona",
            self.contents.personas.iter(),
            route,
        )
    }

    /// One row per thing: its name, description and where it is stated.
    fn table<'b>(
        &self,
        body: &mut String,
        kind: &str,
        things: impl Iterator<Item = (&'b NamedNode, &'b Stated)>,
        route: &str,
    ) -> Result<()> {
        writeln!(
            body,
            "| {kind} | Description | Stories |\n| --- | --- | --- |"
        )?;
        let things: Vec<_> = things.collect(); // bounded: one use case's contents.
        rows(body, &things, |body, (iri, stated)| {
            writeln!(
                body,
                "| {} | {} | {} |",
                self.site.name(iri, route),
                self.site.summary(iri),
                if stated.by_case && stated.stories.is_empty() {
                    "The use case itself".to_owned()
                } else {
                    self.site.names(&stated.stories, route)
                }
            )?;
            Ok(())
        })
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
                    super::story::scenario_name(self.site, scenario),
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
        let elements: Vec<_> = self.contents.elements.iter().collect(); // bounded: one use case's contents.
        rows(body, &elements, |body, (element, uses)| {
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
                .map(|case| link(&case.title, route, &case.route)),
        );
        path.push(format!("**{}**", cell(&self.case.title)));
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
                        link(&child.title, route, &child.route),
                        child
                            .stereotype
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
                .chain(self.site.facts.nodes(&self.case.iri, COMPANION)),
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
            writeln!(
                body,
                "### {title}\n\n| Use case | Stated | Stories that take input \
                 |\n| --- | --- | --- |"
            )?;
            let dependencies: Vec<_> = dependencies.iter().collect(); // bounded: one use case's contents.
            rows(body, &dependencies, |body, (iri, dependency)| {
                writeln!(
                    body,
                    "| {} | {} | {} |",
                    self.site.name(iri, route),
                    if dependency.stated { "Yes" } else { "—" },
                    self.site.names(&dependency.stories, route)
                )?;
                Ok(())
            })?;
        }
        Ok(())
    }

    fn quality(&self, body: &mut String, route: &str) -> Result<()> {
        writeln!(
            body,
            "{} of {} checks are met. Each check asks whether the repository \
             states something; it says nothing about how good that is. A \
             description that only says to-do counts as missing.\n\n| Check | \
             Asked of | Met | Missing on |\n| --- | --- | ---: | --- |",
            self.quality.met(),
            self.quality.total()
        )?;
        for check in &self.quality.checks {
            writeln!(
                body,
                "| {} | {} | {}/{} | {} |",
                check.question,
                check.asked,
                check.met,
                check.total,
                if check.unmet.is_empty() && check.met < check.total {
                    "The use case".to_owned()
                } else {
                    self.site.names(&check.unmet, route)
                }
            )?;
        }
        Ok(())
    }
}

/// The title and subtitle that open every page of a use case.
pub(super) fn heading(site: &Site<'_>, case: &UseCase) -> String {
    let mut body = format!("# {}\n\n", cell(&case.title));
    if let Some(subtitle) = site.facts.subtitle(&case.iri) {
        body.push_str(&cell(subtitle));
        body.push_str("\n\n");
    }
    body
}

/// Add an authored text to the page at `route`.
pub(super) fn embed(
    site: &Site<'_>,
    body: &mut String,
    about: &NamedNode,
    text: &str,
    source: Option<&str>,
    route: &str,
    issues: &mut Issues,
) -> Result<()> {
    let embedded = site.targets().embed(text, source, route, 3)?;
    for lost in embedded.lost {
        issues.add(
            Problem::DocumentLink,
            about,
            format!(
                "{} links to {lost:?}, which is neither a page nor a file of \
                 a known repository",
                source.unwrap_or("a description")
            ),
        );
    }
    body.push_str(&embedded.markdown);
    body.push_str("\n\n");
    Ok(())
}

pub(super) fn files<'a>(
    site: &Site<'_>,
    body: &mut String,
    files: impl Iterator<Item = &'a NamedNode>,
) -> Result<()> {
    for file in files.filter_map(|file| site.file(file)) {
        writeln!(body, "- {file}")?;
    }
    body.push('\n');
    Ok(())
}

pub(super) fn status(site: &Site<'_>, story: &NamedNode) -> String {
    site.names(current_states(site.facts, story), "")
}

/// Write one table row per item, or count those beyond [`MAX_ROWS`].
fn rows<T>(
    body: &mut String,
    items: &[T],
    mut row: impl FnMut(&mut String, &T) -> Result<()>,
) -> Result<()> {
    for item in items.iter().take(MAX_ROWS) {
        row(body, item)?;
    }
    if items.len() > MAX_ROWS {
        writeln!(
            body,
            "\n{} more are not listed.",
            items.len() - MAX_ROWS
        )?;
    }
    body.push('\n');
    Ok(())
}

/// The chapter page: every use case beneath the one it is part of.
pub(super) fn index(site: &Site<'_>) -> Result<String> {
    let model: &Model = site.model;
    let mut body = format!(
        "{} use cases and {} stories, each use case beneath the one it is \
         part of.\n\n",
        model.cases.len(),
        model.stories.len()
    );
    let mut pending: Vec<(usize, &NamedNode)> =
        model.roots.iter().rev().map(|iri| (0, iri)).collect(); // bounded: the use cases.
    while let Some((depth, iri)) = pending.pop() {
        let Some(case) = model.cases.get(iri) else {
            continue
        };
        write!(
            body,
            "{}- {}",
            "    ".repeat(depth),
            link(&case.title, super::routes::ROOT, &case.route)
        )?;
        if let Some(stereotype) = &case.stereotype {
            write!(body, " · {}", cell(stereotype))?;
        }
        if !case.stories.is_empty() {
            write!(body, " · {} stories", case.stories.len())?;
        }
        body.push('\n');
        pending.extend(case.children.iter().rev().map(|iri| (depth + 1, iri)));
    }
    if !model.unclaimed.is_empty() {
        body.push_str("\n## Stories without a use case\n\n");
        rows(&mut body, &model.unclaimed, |body, story| {
            writeln!(body, "- {}", cell(&site.facts.title(story)))?;
            Ok(())
        })?;
    }
    Ok(body)
}

/// Whether the story has an implementation that states its query.
pub(super) fn queries<'a>(
    site: &'a Site<'_>,
    story: &NamedNode,
) -> impl Iterator<Item = &'a NamedNode> {
    implementations(site.facts, story)
        .into_iter()
        .filter(|implementation| site.facts.has_query(implementation))
}
