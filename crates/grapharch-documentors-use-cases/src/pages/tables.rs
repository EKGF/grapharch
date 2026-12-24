//! The lists and tables that the pages of every kind of thing share.
use {
    super::{
        contents::{State, current_states},
        issues::{Issues, Problem},
        kind::Kind,
        object::Object,
        quality::Quality,
        site::Site,
        text::{cell, summary},
        things::stereotype,
        vocabulary::STORY_PERSONA,
    },
    anyhow::Result,
    grapharch_core::plain_text::PlainText,
    oxrdf::NamedNode,
    std::fmt::Write,
};

/// Rows of the longest table; it counts the others.
const MAX_ROWS: usize = 2000;

/// Write one table row per item, or count those beyond [`MAX_ROWS`].
pub(super) fn rows<T>(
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

pub(super) fn lifecycle(
    site: &Site<'_>,
    body: &mut String,
    states: &[State],
) -> Result<()> {
    for state in states {
        let title = cell(&site.facts.title(&state.iri));
        if state.current {
            writeln!(body, "1. **{title}** (current state)")?;
        } else {
            writeln!(body, "1. {title}")?;
        }
    }
    Ok(())
}

/// A column that says something else about each thing of a table.
pub(super) type Extra<'a> = Option<(&'a str, &'a dyn Fn(&NamedNode) -> String)>;

/// Stories, each with its use case, persona and status.
pub(super) fn stories<'a>(
    site: &Site<'_>,
    body: &mut String,
    stories: impl IntoIterator<Item = &'a NamedNode>,
    route: &str,
    extra: Extra<'_>,
) -> Result<()> {
    let stories = site.by_title(stories);
    let column = Stereotypes::of(site, Kind::Story, stories.iter().copied());
    writeln!(
        body,
        "| Story |{}{} Use case | Persona | Status |\n| --- |{}{} --- | --- | \
         --- |",
        column.heading(),
        extra.map_or_else(String::new, |(name, _)| format!(" {name} |")),
        column.rule(),
        extra.map_or("", |_| " --- |"),
    )?;
    rows(body, &stories, |body, story| {
        let home = site
            .model
            .stories
            .get(*story)
            .and_then(|story| story.object.home.as_ref());
        writeln!(
            body,
            "| {} |{}{} {} | {} | {} |",
            site.name(story, route),
            column.cell(site, story),
            extra.map_or_else(String::new, |(_, says)| {
                format!(" {} |", says(story))
            }),
            site.names(home, route),
            site.names(site.facts.nodes(story, STORY_PERSONA), route),
            status(site, story)
        )?;
        Ok(())
    })
}

/// Use cases, each with its stereotype and what `says` returns for it, or
/// its description.
pub(super) fn use_cases<'a>(
    site: &Site<'_>,
    body: &mut String,
    cases: impl IntoIterator<Item = &'a NamedNode>,
    route: &str,
    says: impl Fn(&NamedNode) -> Option<String>,
) -> Result<()> {
    body.push_str(
        "| Use case | Stereotype | Description |\n| --- | --- | --- |\n",
    );
    rows(body, &site.by_title(cases), |body, iri| {
        writeln!(
            body,
            "| {} | {} | {} |",
            site.name(iri, route),
            site.model
                .cases
                .get(*iri)
                .and_then(|case| case.object.badge.as_deref())
                .map_or_else(|| "—".to_owned(), cell),
            says(iri).unwrap_or_else(|| site.summary(iri))
        )?;
        Ok(())
    })
}

/// Personas, outcomes or data elements, each with its description.
pub(super) fn things<'a>(
    site: &Site<'_>,
    body: &mut String,
    kind: Kind,
    things: impl IntoIterator<Item = &'a NamedNode>,
    route: &str,
    extra: Extra<'_>,
) -> Result<()> {
    let things = site.by_title(things);
    let column = Stereotypes::of(site, kind, things.iter().copied());
    writeln!(
        body,
        "| {} |{} Description |{}\n| --- |{} --- |{}",
        match kind {
            Kind::Outcome => "Outcome",
            Kind::Persona => "Persona",
            _ => "Data element",
        },
        column.heading(),
        extra.map_or_else(String::new, |(name, _)| format!(" {name} |")),
        column.rule(),
        extra.map_or("", |_| " --- |"),
    )?;
    rows(body, &things, |body, iri| {
        writeln!(
            body,
            "| {} |{} {} |{}",
            site.name(iri, route),
            column.cell(site, iri),
            site.summary(iri),
            extra.map_or_else(String::new, |(_, says)| {
                format!(" {} |", says(iri))
            }),
        )?;
        Ok(())
    })
}

/// The column that says what kind of outcome or story each one of a table is,
/// when any of them states it.
pub(super) struct Stereotypes(Option<Kind>);

impl Stereotypes {
    pub(super) fn of<'a>(
        site: &Site<'_>,
        kind: Kind,
        mut things: impl Iterator<Item = &'a NamedNode>,
    ) -> Self {
        Self(
            (matches!(kind, Kind::Outcome | Kind::Story) &&
                things
                    .any(|iri| stereotype(site.facts, kind, iri).is_some()))
            .then_some(kind),
        )
    }

    pub(super) fn heading(&self) -> &'static str {
        if self.0.is_some() {
            " Stereotype |"
        } else {
            ""
        }
    }

    pub(super) fn rule(&self) -> &'static str {
        if self.0.is_some() { " --- |" } else { "" }
    }

    pub(super) fn cell(&self, site: &Site<'_>, thing: &NamedNode) -> String {
        let Some(kind) = self.0 else {
            return String::new();
        };
        format!(
            " {} |",
            stereotype(site.facts, kind, thing)
                .map_or_else(|| "—".to_owned(), |title| cell(&title))
        )
    }
}

/// The checks made of one use case or story, `of` which the page is.
pub(super) fn quality(
    site: &Site<'_>,
    body: &mut String,
    quality: &Quality,
    of: &str,
    route: &str,
) -> Result<()> {
    writeln!(
        body,
        "{} of {} checks are met. Each check asks whether the repository \
         states something; it says nothing about how good that is. A \
         description that only says to-do counts as missing.\n\n| Check | \
         Asked of | Met | Missing on |\n| --- | --- | ---: | --- |",
        quality.met(),
        quality.total()
    )?;
    for check in &quality.checks {
        writeln!(
            body,
            "| {} | {} | {}/{} | {} |",
            check.question,
            check.asked,
            check.met,
            check.total,
            if check.unmet.is_empty() && check.met < check.total {
                of.to_owned()
            } else {
                site.names(&check.unmet, route)
            }
        )?;
    }
    Ok(())
}

/// The description of a thing whose page already opens with its start: each
/// plain text that the page does not show in full elsewhere, and the
/// authored Markdown. The sentence that tells a story is shown before it, and
/// is not repeated. `source` is the file it is from, if that is not known
/// better.
pub(super) fn description(
    site: &Site<'_>,
    object: &Object,
    body: &mut String,
    source: Option<&str>,
    route: &str,
    issues: &mut Issues,
) -> Result<()> {
    let (facts, iri) = (site.facts, &object.iri);
    let told = object.told(site);
    let untold = |text: &str| {
        told.as_ref()
            .map_or_else(|| text.to_owned(), |told| told.without(text))
    };
    let markdown = facts
        .markdown(iri)
        .map(|text| {
            told.as_ref().map_or_else(
                || text.to_owned(),
                |told| told.without_in_markdown(text),
            )
        })
        .filter(|text| !text.trim().is_empty());
    let markdown = markdown.as_deref();
    let lead = object.lead(site);
    // bounded: one text for each property.
    let mut shown: Vec<String> = markdown.map(words).into_iter().collect();
    for text in facts.descriptions(iri) {
        let text = untold(text);
        let said = words(&text);
        if said.is_empty() {
            continue;
        }
        let text = PlainText::new(&text);
        // A short text beside the Markdown of a use case sums it up, and is
        // in full in the lists that name the use case.
        let brief = object.kind == Kind::UseCase &&
            markdown.is_some() &&
            summary(said.as_str()) == text.cell();
        if !brief &&
            lead.as_deref() != Some(text.cell().as_str()) &&
            !shown.iter().any(|shown| shown.contains(&said))
        {
            writeln!(body, "{}\n", text.prose())?;
            shown.push(said);
        }
    }
    if let Some(text) = markdown {
        let source = site.origins.get(iri).map(String::as_str).or(source);
        embed(site, body, iri, text, source, route, issues)?;
    }
    Ok(())
}

/// Say that nothing describes a thing, when that is so.
pub(super) fn undescribed(
    site: &Site<'_>,
    object: &Object,
    body: &mut String,
) -> Result<()> {
    let (facts, iri) = (site.facts, &object.iri);
    if facts
        .markdown(iri)
        .is_none_or(|text| text.trim().is_empty()) &&
        facts.description(iri).is_none() &&
        facts.subtitle(iri).is_none()
    {
        writeln!(
            body,
            "This {} is not described.\n",
            object.kind.name()
        )?;
    }
    Ok(())
}

/// The words of `text`, whatever its layout.
fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ") // bounded: one text.
}
