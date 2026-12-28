//! The quality section of a use case: its score, what that is the mean of,
//! its parts, and what each question found.
use {
    super::{
        body::CaseBody,
        model::UseCase,
        share::{Count, Early},
        standing::{Group, QUESTIONS, Tally},
        text::measure,
    },
    anyhow::Result,
    grapharch_core::content_blocks::Boundary,
    grapharch_documentor_support::object_pages::table::{Column, Room, Table},
    std::fmt::Write,
};

const GROUPS: [(Group, &str, &str); 2] = [
    (
        Group::Described,
        "Described",
        "What the repository states about the use cases and their stories.",
    ),
    (
        Group::Tested,
        "Tested",
        "Stories with a scenario, which is an example of what the story \
         returns or changes. GraphArch does not run scenarios.",
    ),
];
const NOTHING: &str = "Nothing to measure";

/// `count` with the noun for it.
fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// What was found, or what is there already when nothing is asked yet.
fn measured(count: Count, early: Option<Early>) -> String {
    match early {
        Some(early) => early.to_string(),
        None if count.of == 0 => format!("{NOTHING}."),
        None => measure(&count.measure()),
    }
}

/// The same in a table.
fn in_cell(tally: &Tally, group: Group) -> String {
    let count = tally.group(group);
    match tally.early_group(group) {
        Some(early) => early.cell(),
        None if count.of == 0 => NOTHING.to_owned(),
        None => measure(&count.measure()),
    }
}

impl CaseBody<'_> {
    pub(super) fn tally(&self) -> Tally {
        let site = self.site;
        site.standing.tally(&site.order.part(&self.case.object.iri))
    }

    pub(super) fn quality(&self, body: &mut String, route: &str) -> Result<()> {
        let tally = self.tally();
        Self::score(body, &tally)?;
        Self::later(body, &tally)?;
        self.parts(body, route)?;
        self.questions(body, &tally, route)
    }

    fn score(body: &mut String, tally: &Tally) -> Result<()> {
        let groups = GROUPS.map(|(group, name, says)| {
            (
                name,
                says,
                tally.group(group),
                tally.early_group(group),
            )
        });
        let asked: Vec<&str> = groups
            .iter()
            .filter(|(_, _, count, _)| count.of > 0)
            .map(|(name, ..)| *name)
            .collect(); // bounded: GROUPS.
        let mut over = String::from("this use case");
        if tally.cases > 1 {
            write!(over, " and the {} beneath it", tally.cases - 1)?;
        }
        if tally.stories > 0 {
            write!(
                over,
                ", with {} {}",
                if tally.cases > 1 { "their" } else { "its" },
                counted(tally.stories, "story", "stories")
            )?;
        }
        body.push_str(&Boundary::Score.markdown()?);
        writeln!(body, "**{}**\n", tally.score().text())?;
        match asked.as_slice() {
            [one] => {
                let other = if groups.iter().any(|group| group.3.is_some()) {
                    if tally.unknown == 0 {
                        "Nothing in the other group is due yet, so it is"
                    } else {
                        "Nothing in the other group is known to be due, so it \
                         is"
                    }
                } else {
                    "The other group has nothing to measure, and is"
                };
                writeln!(
                    body,
                    "The share of *{one}* alone, over {over}. {other} left \
                     out.\n"
                )?;
            },
            many => {
                writeln!(
                    body,
                    "The mean of the shares of *{}*, over {over}.\n",
                    many.join("* and *")
                )?;
            },
        }
        for (name, says, count, early) in groups {
            writeln!(
                body,
                "- **{name}** {} {says}",
                measured(count, early)
            )?;
        }
        body.push_str(&Boundary::End.markdown()?);
        body.push_str(
            "Each check asks whether the repository states something; it says \
             nothing about how good that is.\n\n",
        );
        Ok(())
    }

    /// Which stories are not asked what comes later in their lifecycle.
    fn later(body: &mut String, tally: &Tally) -> Result<()> {
        let left_out = tally.planning + tally.unknown;
        if tally.stories == 0 {
            return Ok(());
        }
        body.push_str(
            "An implementation, data elements and a scenario come after \
             planning. These checks count only stories in a state past the \
             first phase of their lifecycle, and stories that state no \
             lifecycle.",
        );
        let asked = counted(left_out, "story is", "stories are");
        let they = if left_out == 1 { "it is" } else { "they are" };
        match (tally.planning, tally.unknown) {
            (0, 0) => {},
            (_, 0) => {
                write!(
                    body,
                    " {asked} not asked, because {they} in the first phase."
                )?
            },
            (0, _) => {
                write!(
                    body,
                    " {asked} not asked, because {they} without a stated \
                     place among the phases."
                )?
            },
            (planning, unknown) => {
                write!(
                    body,
                    " {asked} not asked: {planning} in the first phase and \
                     {unknown} without a stated place among the phases."
                )?
            },
        }
        body.push_str("\n\n");
        Ok(())
    }

    /// The use cases that this one consists of, the lowest score first.
    fn parts(&self, body: &mut String, route: &str) -> Result<()> {
        let site = self.site;
        // bounded: the use cases.
        let mut parts: Vec<(&UseCase, Tally)> = site
            .by_title(self.case.consists_of())
            .into_iter()
            .filter_map(|iri| site.model.cases.get(iri))
            .map(|case| {
                let part = site.order.part(&case.object.iri);
                (case, site.standing.tally(&part))
            })
            .collect();
        if parts.is_empty() {
            return Ok(());
        }
        // They are by title, which stays the order of equal scores.
        parts.sort_by_key(|(_, tally)| tally.score().rank());
        body.push_str("### Parts, lowest first\n\n");
        body.push_str(&Boundary::Listing { filters: Vec::new() }.markdown()?);
        let written = Table(vec![
            Some(Column::Text("Use case")),
            Some(Column::Text("Score")),
            Some(Column::Text("Described")),
            Some(Column::Text("Tested")),
        ])
        .fill(body, &parts, Room::Repeated, |(case, tally)| {
            Ok([
                self.part(case, route),
                tally.score().measure().map_or_else(
                    || NOTHING.to_owned(),
                    |score| measure(&score),
                ),
                in_cell(tally, Group::Described),
                in_cell(tally, Group::Tested),
            ])
        })?;
        body.push_str(&Boundary::End.markdown()?);
        let left_out = parts.len() - written;
        if left_out > 0 {
            writeln!(body, "Not listed here: {left_out}.\n")?;
        }
        Ok(())
    }

    /// The name of a part, and where it counts when that is not here.
    fn part(&self, part: &UseCase, route: &str) -> String {
        let name = self.site.name(&part.object.iri, route);
        match &part.parent {
            Some(parent) if *parent != self.case.object.iri => {
                format!(
                    "{name} **Counts beneath {}**",
                    self.site.name(parent, route)
                )
            },
            _ => name,
        }
    }

    /// Every question, with what does not meet it.
    fn questions(
        &self,
        body: &mut String,
        tally: &Tally,
        route: &str,
    ) -> Result<()> {
        let site = self.site;
        let part = site.order.part(&self.case.object.iri);
        body.push_str("### Checks\n\n");
        body.push_str(&Boundary::Checks.markdown()?);
        for (index, (question, count)) in
            QUESTIONS.iter().zip(tally.counts).enumerate()
        {
            writeln!(
                body,
                "- **{}** *{}{}*\n    - {}",
                question.name,
                question.asks,
                if question.is_later() {
                    " Asked after planning."
                } else {
                    ""
                },
                measured(count, tally.early(index))
            )?;
            let missing = count.of - count.met;
            if missing == 0 {
                continue;
            }
            let named = site.standing.missing(index, &part);
            let rest = missing - named.len();
            write!(body, "    - Missing in ")?;
            body.push_str(&site.names(named, route));
            if rest > 0 {
                write!(body, " and {rest} more")?;
            }
            body.push('\n');
        }
        body.push_str(&Boundary::End.markdown()?);
        Ok(())
    }
}
