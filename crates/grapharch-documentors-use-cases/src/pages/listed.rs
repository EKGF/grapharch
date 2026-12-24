//! The outcomes, personas and stories of a use case and of those beneath it:
//! who states each, and how it stands.
use {
    super::{
        beneath::{Found, Row},
        body::CaseBody,
        contents::{Stated, elements, outcomes},
        kind::Kind,
        reach::Far,
        site::MAX_NAMED,
        table::{Column, Table, full, stated},
        tables::status,
        text::{cell, code},
        things::stereotype,
        vocabulary::{HAS_SCENARIO, STORY_INPUT, STORY_OUTPUT, STORY_PERSONA},
    },
    anyhow::Result,
    grapharch_core::{content_blocks::Boundary, measure::NOT_STATED},
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt::Write,
    },
};

/// Stories that a cell names before it counts the others.
const FEW: usize = 3;

/// Who says that a use case has a thing.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    This,
    Stories,
    /// It owns a persona, which does not say that it involves it.
    Owner,
    Beneath,
    StoriesBeneath,
    OwnerBeneath,
}

impl Source {
    const fn name(self) -> &'static str {
        match self {
            Self::This => "This use case",
            Self::Stories => "Its stories",
            Self::Owner => "Owned by this use case",
            Self::Beneath => "Use cases beneath",
            Self::StoriesBeneath => "Stories beneath",
            Self::OwnerBeneath => "Owned by use cases beneath",
        }
    }

    /// Who says so in the use case that `stated` is of.
    fn of(stated: &Stated, beneath: bool) -> impl Iterator<Item = Self> {
        let [case, stories, owner] = if beneath {
            [Self::Beneath, Self::StoriesBeneath, Self::OwnerBeneath]
        } else {
            [Self::This, Self::Stories, Self::Owner]
        };
        let by_story = !stated.stories.is_empty();
        [
            (stated.by_case, case),
            (by_story, stories),
            (!stated.by_case && !by_story, owner),
        ]
        .into_iter()
        .filter_map(|(holds, source)| holds.then_some(source))
    }
}

impl CaseBody<'_> {
    /// The things of `kind`, in one list that readers can filter.
    pub(super) fn listed(
        &self,
        body: &mut String,
        kind: Kind,
        route: &str,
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
            self.rows(body, kind, kinds, &own, None, route)?;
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
        if found.rows.is_empty() || full(body) {
            writeln!(
                body,
                "They have {all}. Each of them lists its own.\n"
            )?;
            return Ok(());
        }
        let things: Vec<&NamedNode> =
            found.rows.iter().map(|row| row.thing).collect(); // bounded: MOST.
        let rows = Some(&found.rows[..]);
        let more = all - self.rows(body, kind, kinds, &things, rows, route)?;
        if more > 0 {
            writeln!(
                body,
                "{more} more are not listed here. Each use case lists its \
                 own.\n"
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
        .fill(body, things, case.is_some(), |iri| {
            let through = site.reach_outcomes.within(iri, &part);
            Ok([
                format!(
                    "{} **{}**",
                    site.name(iri, route),
                    Some(site.summary(iri))
                        .filter(|text| text != "—")
                        .unwrap_or_else(|| "No description".to_owned())
                ),
                match through.far(site.facts) {
                    Far::NoStory => "*No story yet*".to_owned(),
                    Far::NotStated => format!("*{NOT_STATED}*"),
                    Far::States(measure) => code(&measure.to_string()),
                },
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
        .fill(body, things, case.is_some(), |iri| {
            let through = site.reach_personas.within(iri, &part);
            let all = site.things.get(iri);
            Ok([
                site.name(iri, route),
                owner(iri),
                stated(site.summary(iri)),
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
        .fill(body, things, case.is_some(), |story| {
            let elements: BTreeSet<NamedNode> = [STORY_INPUT, STORY_OUTPUT]
                .into_iter()
                .flat_map(|property| elements(facts, story, property))
                .collect(); // bounded: one story's facts.
            let scenarios = facts.nodes(story, HAS_SCENARIO).count();
            Ok([
                site.name(story, route),
                owner(story),
                self.stereotype(Kind::Story, story),
                stated(site.names(facts.nodes(story, STORY_PERSONA), route)),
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

    fn stereotype(&self, kind: Kind, iri: &NamedNode) -> String {
        stereotype(self.site.facts, kind, iri)
            .map_or_else(|| NOT_STATED.to_owned(), |title| cell(&title))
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
        sources
            .into_iter()
            .map(|source| {
                match own.filter(|_| source == Source::Stories) {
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
            .join(" · ")
    }

    /// The rows from the use cases beneath this one.
    pub(super) fn found(&self, kind: Kind) -> Found<'_> {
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
}
