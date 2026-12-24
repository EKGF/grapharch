//! What a use case depends on and what depends on it, as a diagram and as
//! tables with the same facts.
use {
    super::{
        beneath::MOST,
        body::CaseBody,
        kind::{Kind, Part},
        routes::relative,
        table::{Column, Table, stated},
        text::{cell, code},
        things::stereotype,
    },
    anyhow::Result,
    grapharch_core::{anchor, content_blocks::Boundary, measure::NOT_STATED},
    oxrdf::NamedNode,
    std::{collections::BTreeSet, fmt::Write},
};

/// Boxes of one group in the diagram.
const BOXES: usize = 8;

/// On which side of the use case a group is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// What it belongs to and what relies on it.
    Before,
    /// What it consists of and relies on.
    After,
}

/// Things that one use case has to do with in the same way.
struct Group<'a> {
    name:   &'static str,
    anchor: &'static str,
    side:   Side,
    /// The section that lists the same things, whose links these repeat.
    listed: Option<Part>,
    // bounded: the use cases or stories.
    things: Vec<&'a NamedNode>,
}

impl CaseBody<'_> {
    /// Every group that has something, each thing once in it.
    fn groups(&self) -> Vec<Group<'_>> {
        let (case, contents) = (self.case, self.contents);
        // bounded: five groups, of the use cases or stories.
        let mut groups = vec![
            self.group_of(
                "Part of",
                "surroundings-part-of",
                Side::Before,
                None,
                case.parent.iter().chain(&case.also_in).collect(),
            ),
            self.group_of(
                "Used by",
                "surroundings-used-by",
                Side::Before,
                None,
                contents.used_by.iter().collect(),
            ),
            self.group_of(
                "Consists of",
                "surroundings-consists-of",
                Side::After,
                Some(Part::Ownership),
                case.children.iter().collect(),
            ),
            self.group_of(
                "Uses",
                "surroundings-uses",
                Side::After,
                None,
                contents.uses.iter().collect(),
            ),
            self.group_of(
                "Its stories",
                "surroundings-stories",
                Side::After,
                Some(Part::Stories),
                case.stories.iter().collect(),
            ),
        ];
        groups.retain(|group| !group.things.is_empty());
        groups
    }

    fn group_of<'b>(
        &'b self,
        name: &'static str,
        anchor: &'static str,
        side: Side,
        listed: Option<Part>,
        things: Vec<&'b NamedNode>,
    ) -> Group<'b> {
        let this = &self.case.object.iri;
        let things = things.into_iter().filter(|iri| *iri != this);
        Group {
            name,
            anchor,
            side,
            listed,
            things: self.site.by_title(things),
        }
    }

    /// How many different things the section shows.
    pub(super) fn surrounding(&self) -> usize {
        self.groups()
            .iter()
            .flat_map(|group| &group.things)
            .collect::<BTreeSet<_>>() // bounded: see `Group::things`.
            .len()
    }

    pub(super) fn dependencies(
        &self,
        body: &mut String,
        route: &str,
    ) -> Result<()> {
        let groups = self.groups();
        if groups.is_empty() {
            return Ok(());
        }
        let label = "What this use case is part of, what uses it, what it \
                     consists of, what it uses and its stories. The tables \
                     beneath say the same.";
        body.push_str(
            &Boundary::Surroundings { label: label.to_owned() }.markdown()?,
        );
        self.side(body, &groups, Side::Before, route)?;
        writeln!(body, "\n**{}**\n", cell(&self.case.object.title))?;
        self.side(body, &groups, Side::After, route)?;
        body.push_str(&Boundary::End.markdown()?);
        for group in &groups {
            self.group(body, group, route)?;
        }
        Ok(())
    }

    /// The boxes on one side of the use case.
    fn side(
        &self,
        body: &mut String,
        groups: &[Group<'_>],
        side: Side,
        route: &str,
    ) -> Result<()> {
        for group in groups.iter().filter(|group| group.side == side) {
            let count = group.things.len();
            writeln!(
                body,
                "- **{}** {}",
                group.name,
                code(&count.to_string())
            )?;
            // One more is not worth a click.
            let shown = if count > BOXES + 1 { BOXES } else { count }
                .min(self.shown(group));
            for iri in &group.things[..shown] {
                writeln!(body, "    - {}", self.site.name(iri, route))?;
            }
            if count > shown {
                writeln!(
                    body,
                    "    - [and {} more](#{})",
                    count - shown,
                    group.anchor
                )?;
            }
        }
        Ok(())
    }

    /// How many things of a group have a row. What another section lists as
    /// well has no more links than the lists from beneath.
    fn shown(&self, group: &Group<'_>) -> usize {
        let most = match group.listed {
            Some(_) => self.site.beneath.share().min(MOST),
            None => usize::MAX,
        };
        group.things.len().min(most)
    }

    fn group(
        &self,
        body: &mut String,
        group: &Group<'_>,
        route: &str,
    ) -> Result<()> {
        let site = self.site;
        writeln!(
            body,
            "### {}\n\n[]({}{})\n",
            group.name,
            anchor::PREFIX,
            group.anchor
        )?;
        let kind = if group.listed == Some(Part::Stories) {
            Kind::Story
        } else {
            Kind::UseCase
        };
        let table = Table(vec![
            Some(Column::Text(match kind {
                Kind::Story => "Story",
                _ => "Use case",
            })),
            Some(Column::Text("Stereotype")),
            Some(Column::Text("Description")),
        ]);
        let cells = |iri: &&NamedNode| {
            Ok([
                site.name(iri, route),
                stereotype(site.facts, kind, iri).map_or_else(
                    || NOT_STATED.to_owned(),
                    |title| cell(&title),
                ),
                stated(site.summary(iri)),
            ])
        };
        let things = &group.things;
        let repeated = group.listed.is_some();
        let most = &things[..self.shown(group)];
        let shown = table.fill(body, most, repeated, cells)?;
        if let Some(part) = group.listed.filter(|_| shown < things.len()) {
            writeln!(
                body,
                "Not listed here: {}. All are in [{}]({}).\n",
                things.len() - shown,
                part.label(),
                if site.apart(Kind::UseCase) {
                    let object = &self.case.object.route;
                    relative(
                        route,
                        &format!("{object}{}index.md", part.segment()),
                    )
                } else {
                    site.section(&self.case.object, part)
                }
            )?;
        }
        Ok(())
    }
}
