//! The outcomes, personas and stories of a use case and of those beneath it:
//! who states each, and how it stands.
use {
    super::{
        beneath::{Found, Row},
        body::CaseBody,
        contents::{elements, involvement, outcomes},
        issues::{Issues, Problem},
        kind::Kind,
        site::Site,
        source::Source,
        tables::status,
        text::{cell, summary, values},
        things::stereotype,
        vocabulary::{HAS_SCENARIO, STORY_INPUT, STORY_OUTPUT, STORY_PERSONA},
    },
    anyhow::Result,
    grapharch_core::{
        content_blocks::Boundary,
        measure::{NOT_STATED, Values},
    },
    grapharch_documentor_support::object_pages::table::{
        Column,
        Room,
        Table,
        stated,
    },
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt::Write,
    },
};

/// Stories that a cell names before it counts the others.
const FEW: usize = 3;

impl CaseBody<'_> {
    /// The things of `kind`, in one list that readers can filter.
    pub(super) fn listed(
        &self,
        body: &mut String,
        kind: Kind,
        route: &str,
        issues: &mut Issues,
    ) -> Result<()> {
        let own = self.site.by_title(self.contents.things(self.case, kind));
        let found = self.found(kind);
        let all = own
            .iter()
            .copied()
            .chain(found.rows.iter().map(|row| row.thing));
        // One column for both tables, or for neither.
        let kinds = matches!(kind, Kind::Outcome | Kind::Story) &&
            all.into_iter()
                .any(|iri| stereotype(self.site.facts, kind, iri).is_some());
        let filters = match kind {
            Kind::Story => &["Persona", "Stereotype"][..],
            Kind::Outcome => &["Stated by", "How far"],
            _ => &[],
        };
        let filters = filters
            .iter()
            .filter(|name| kinds || **name != "Stereotype")
            .map(|name| (*name).to_owned())
            .collect(); // bounded: the filters above.
        body.push_str(&Boundary::Listing { filters }.markdown()?);
        if own.is_empty() {
            body.push_str("This use case has none itself.\n\n");
        } else {
            let rows = self.rows(body, kind, kinds, &own, None, route)?;
            if rows < own.len() {
                writeln!(
                    body,
                    "{} more are not listed: this page has no room for them.\n",
                    own.len() - rows
                )?;
                issues.add(
                    Problem::PageTooLong,
                    &self.case.object.iri,
                    format!("{route} is longer than a page can be"),
                );
            }
        }
        self.beneath(body, kind, kinds, &found, route)?;
        body.push_str(&Boundary::End.markdown()?);
        Ok(())
    }

    /// What the use cases beneath this one have of `kind`, and which.
    fn beneath(
        &self,
        body: &mut String,
        kind: Kind,
        kinds: bool,
        found: &Found<'_>,
        route: &str,
    ) -> Result<()> {
        if !self.site.beneath.has(&self.case.object.iri, kind) {
            return Ok(());
        }
        body.push_str("### From the use cases beneath it\n\n");
        let all = found.rows.len() + found.more;
        let things: Vec<&NamedNode> =
            found.rows.iter().map(|row| row.thing).collect(); // bounded: MOST.
        let rows = Some(&found.rows[..]);
        let more = all - self.rows(body, kind, kinds, &things, rows, route)?;
        if more > 0 {
            writeln!(
                body,
                "Not listed here: {more}. Each use case lists its own.\n"
            )?;
        }
        Ok(())
    }

    /// One table of `things`; `owners` are the use cases beneath this one
    /// that have them, when these are not its own. Returns its rows.
    fn rows(
        &self,
        body: &mut String,
        kind: Kind,
        kinds: bool,
        things: &[&NamedNode],
        owners: Option<&[Row<'_>]>,
        route: &str,
    ) -> Result<usize> {
        let owners: Option<BTreeMap<&NamedNode, &Row<'_>>> = owners
            .map(|rows| rows.iter().map(|row| (row.thing, row)).collect()); // bounded: MOST.
        let case = owners.is_some().then_some(Column::Text("Use case"));
        let owner = |iri: &NamedNode| {
            owners
                .as_ref()
                .and_then(|owners| owners.get(iri))
                .map(|row| self.owners(row, route))
                .unwrap_or_default()
        };
        match kind {
            Kind::Outcome => {
                self.outcomes(body, kinds, things, case, owner, route)
            },
            Kind::Persona => self.personas(body, things, case, owner, route),
            _ => self.stories(body, kinds, things, case, owner, route),
        }
    }

    /// The use cases that the row of a thing names.
    pub(super) fn owners(&self, row: &Row<'_>, route: &str) -> String {
        let mut cases = self.site.names(row.owners.iter().copied(), route);
        if row.others > 0 {
            let _ = write!(cases, " and {} more", row.others);
        }
        cases
    }

    fn outcomes(
        &self,
        body: &mut String,
        kinds: bool,
        things: &[&NamedNode],
        case: Option<Column>,
        owner: impl Fn(&NamedNode) -> String,
        route: &str,
    ) -> Result<usize> {
        let site = self.site;
        let part = site.order.part(&self.case.object.iri);
        Table(vec![
            // With its description: the numbers need the width.
            Some(Column::Text("Outcome")),
            Some(Column::Text("How far")),
            case,
            kinds.then_some(Column::Text("Stereotype")),
            Some(Column::Text("Stated by")),
            Some(Column::Number("Stories")),
            Some(Column::Number("Personas")),
            Some(Column::Number("Data elements")),
        ])
        .fill(body, things, self.room(case), |iri| {
            let through = site.reach_outcomes.within(iri, &part);
            Ok([
                format!(
                    "{} **{}**",
                    site.name(iri, route),
                    Some(site.summary(iri))
                        .filter(|text| text != "—")
                        .unwrap_or_else(|| "No description".to_owned())
                ),
                through.far(site.facts).cell(),
                owner(iri),
                self.stereotype(Kind::Outcome, iri),
                self.sources(Kind::Outcome, iri, route),
                through.stories().to_string(),
                through.personas(site.facts).to_string(),
                through.elements(site.facts).to_string(),
            ])
        })
    }

    fn personas(
        &self,
        body: &mut String,
        things: &[&NamedNode],
        case: Option<Column>,
        owner: impl Fn(&NamedNode) -> String,
        route: &str,
    ) -> Result<usize> {
        let site = self.site;
        let part = site.order.part(&self.case.object.iri);
        Table(vec![
            Some(Column::Text("Persona")),
            case,
            Some(Column::Text("Description")),
            Some(Column::Text("Named by")),
            Some(Column::Number("Stories here")),
            Some(Column::Number("Stories in all")),
            Some(Column::Number("Outcomes")),
        ])
        .fill(body, things, self.room(case), |iri| {
            let through = site.reach_personas.within(iri, &part);
            let all = site.things.get(iri);
            Ok([
                site.name(iri, route),
                owner(iri),
                // What it does here says more than what it is in general.
                involvement(site.facts, iri, &self.case.object.iri)
                    .filter(|_| case.is_none())
                    .map_or_else(|| stated(site.summary(iri)), summary),
                self.sources(Kind::Persona, iri, route),
                through.stories().to_string(),
                all.map_or(0, |thing| thing.uses.stories.len()).to_string(),
                through.outcomes(site.facts).to_string(),
            ])
        })
    }

    fn stories(
        &self,
        body: &mut String,
        kinds: bool,
        things: &[&NamedNode],
        case: Option<Column>,
        owner: impl Fn(&NamedNode) -> String,
        route: &str,
    ) -> Result<usize> {
        let (site, facts) = (self.site, self.site.facts);
        Table(vec![
            Some(Column::Text("Story")),
            case,
            kinds.then_some(Column::Text("Stereotype")),
            Some(Column::Text("Persona")),
            // The rows from beneath leave their links to the stories' pages.
            case.is_none().then_some(Column::Text("Outcome")),
            Some(Column::Text("Status")),
            Some(Column::Number("Data elements")),
            Some(Column::Number("Scenarios")),
        ])
        .fill(body, things, self.room(case), |story| {
            let elements: BTreeSet<NamedNode> = [STORY_INPUT, STORY_OUTPUT]
                .into_iter()
                .flat_map(|property| elements(facts, story, property))
                .collect(); // bounded: one story's facts.
            let scenarios = facts.nodes(story, HAS_SCENARIO).count();
            Ok([
                site.name(story, route),
                owner(story),
                self.chosen_stereotype(story),
                self.chosen_personas(story, route),
                if case.is_none() {
                    stated(site.names(outcomes(facts, story), route))
                } else {
                    String::new()
                },
                stated(status(site, story)),
                if elements.is_empty() {
                    NOT_STATED.to_owned()
                } else {
                    elements.len().to_string()
                },
                if scenarios == 0 {
                    "No scenario yet".to_owned()
                } else {
                    scenarios.to_string()
                },
            ])
        })
    }

    /// The room for a table, which has the column `case` when its rows are
    /// from beneath.
    fn room(&self, case: Option<Column>) -> Room {
        match case {
            None => Room::Own,
            Some(_) if self.site.apart(Kind::UseCase) => Room::Repeated,
            Some(_) => Room::Shared,
        }
    }

    fn stereotype(&self, kind: Kind, iri: &NamedNode) -> String {
        stereotype(self.site.facts, kind, iri)
            .map_or_else(|| NOT_STATED.to_owned(), |title| cell(&title))
    }

    /// The stereotype of a story, by which readers can choose it.
    fn chosen_stereotype(&self, story: &NamedNode) -> String {
        let title = stereotype(self.site.facts, Kind::Story, story);
        format!(
            "{}{}",
            self.stereotype(Kind::Story, story),
            Self::choice(title.into_iter())
        )
    }

    /// The personas of a story, all of which are values.
    fn chosen_personas(&self, story: &NamedNode, route: &str) -> String {
        let facts = self.site.facts;
        let personas = || facts.nodes(story, STORY_PERSONA);
        format!(
            "{}{}",
            stated(self.site.names(personas(), route)),
            Self::choice(personas().map(|persona| facts.title(persona)))
        )
    }

    /// The values of a cell, or that the repository does not say it.
    fn choice(found: impl Iterator<Item = String>) -> String {
        let found: Vec<String> = found.collect(); // bounded: one thing's facts.
        values(&Values {
            none:   found.is_empty().then(|| NOT_STATED.to_owned()),
            values: found,
        })
    }

    /// Who says that the use case, or one beneath it, has a thing.
    fn sources(&self, kind: Kind, iri: &NamedNode, route: &str) -> String {
        let of = |case: &NamedNode| {
            let contents = self.site.contents.get(case)?;
            match kind {
                Kind::Outcome => &contents.outcomes,
                _ => &contents.personas,
            }
            .get(iri)
        };
        let this = &self.case.object.iri;
        let own = of(this);
        let sources: BTreeSet<Source> = own
            .into_iter()
            .flat_map(|stated| Source::of(stated, false))
            .chain(
                self.site
                    .beneath
                    .owners(this, kind, iri)
                    .filter_map(of)
                    .flat_map(|stated| Source::of(stated, true)),
            )
            .collect(); // bounded: the sources.
        let names = sources
            .iter()
            .map(|source| {
                match own.filter(|_| *source == Source::Stories) {
                    Some(stated) => {
                        format!(
                            "*{}*: {}",
                            source.name(),
                            self.site.first_names(
                                stated.stories.iter().map(|iri| (iri, None)),
                                FEW,
                                route
                            )
                        )
                    },
                    None => format!("*{}*", source.name()),
                }
            })
            .collect::<Vec<_>>() // bounded: the sources.
            .join(" · ");
        if kind != Kind::Outcome {
            return names;
        }
        let sources = sources.iter().map(|source| source.name().to_owned());
        format!("{names}{}", Self::choice(sources))
    }

    /// The rows from the use cases beneath this one.
    pub(super) fn found(&self, kind: Kind) -> Found<'_> {
        let own = self.contents.things(self.case, kind).into_iter().collect(); // bounded: one use case's facts.
        let facts = self.site.facts;
        self.site
            .beneath
            .of(&self.case.object.iri, kind, &own, |thing| {
                Site::linked(facts, kind, thing)
            })
    }
}
