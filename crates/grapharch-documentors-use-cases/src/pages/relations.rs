//! What a thing has to do with others, as the rows of its overview: the
//! name of each relationship, what it means, and the other things.
use {
    super::{
        kind::Part,
        object::Object,
        site::Site,
        text::{cell, code, shortened},
    },
    anyhow::Result,
    grapharch_core::{content_blocks::Boundary, markdown_escape::line},
    oxrdf::NamedNode,
    std::fmt::Write,
};

/// Things of one row, when a section lists them all.
const FIRST: usize = 4;
/// Things of one row that no section lists.
const MOST: usize = 12;
/// Characters of the description of one thing.
const DESCRIPTION: usize = 160;

/// What a row adds to one of its things.
#[derive(Default)]
pub(super) struct Note {
    /// A badge after the one that says which kind of its sort it is.
    pub(super) badge: Option<&'static str>,
    /// Why the thing is there, as Markdown.
    pub(super) why:   Option<String>,
}

impl Note {
    pub(super) fn badge(badge: Option<&'static str>) -> Self {
        Self { badge, why: None }
    }

    pub(super) fn why(why: Option<String>) -> Self { Self { badge: None, why } }
}

pub(super) struct Relations<'a> {
    site:   &'a Site<'a>,
    object: &'a Object,
    rows:   String,
}

impl<'a> Relations<'a> {
    pub(super) fn new(site: &'a Site<'a>, object: &'a Object) -> Self {
        Self { site, object, rows: String::new() }
    }

    fn head(&mut self, name: &str, means: &str) {
        self.rows.push_str(&format!("- **{name}** *{means}*\n"));
    }

    /// A row of `things`, by title; none without any. `all` is the part that
    /// lists every one of them.
    pub(super) fn row<'b>(
        &mut self,
        words: (&str, &str),
        things: impl IntoIterator<Item = &'b NamedNode>,
        all: Option<Part>,
        note: impl Fn(&NamedNode) -> Note,
    ) -> Result<()> {
        // The name of the row says what its things are: a badge that repeats
        // it for each of them says nothing.
        let route = &self.object.route;
        let things = self.site.by_title(things);
        self.add(words, &things, things.len(), all, |site, iri| {
            (
                site.name(iri, route),
                site.stereotype(iri),
                note(iri),
            )
        })
    }

    /// A row of things that are no use cases or parts of one, each with a
    /// link to its own address, in the order of `things`: the first of
    /// `count` that `all` lists.
    pub(super) fn references(
        &mut self,
        words: (&str, &str),
        things: &[&NamedNode],
        count: usize,
        all: Part,
        note: impl Fn(&NamedNode) -> Note,
    ) -> Result<()> {
        self.add(words, things, count, Some(all), |site, iri| {
            (site.reference(iri), None, note(iri))
        })
    }

    /// A row of things of any kind, each with a badge that says which.
    pub(super) fn mixed<'b>(
        &mut self,
        words: (&str, &str),
        things: impl IntoIterator<Item = &'b NamedNode>,
        note: impl Fn(&NamedNode) -> Note,
    ) -> Result<()> {
        let route = &self.object.route;
        let things = self.site.by_title(things);
        self.add(words, &things, things.len(), None, |site, iri| {
            (site.name(iri, route), site.badge(iri), note(iri))
        })
    }

    /// How many of `count` things a row has when a section lists them all.
    pub(super) const fn shown(count: usize) -> usize {
        // One more is not worth a click.
        if count > FIRST + 1 { FIRST } else { count }
    }

    fn add(
        &mut self,
        (name, means): (&str, &str),
        things: &[&NamedNode],
        count: usize,
        all: Option<Part>,
        says: impl Fn(&Site<'_>, &NamedNode) -> (String, Option<String>, Note),
    ) -> Result<()> {
        if things.is_empty() {
            return Ok(());
        }
        self.head(name, means);
        let shown = match all {
            Some(_) => Self::shown(count),
            None => MOST,
        };
        for iri in things.iter().take(shown) {
            let (name, badge, note) = says(self.site, iri);
            self.thing(iri, &name, badge.as_deref(), note)?;
        }
        if count > shown {
            match all {
                Some(part) => {
                    writeln!(
                        self.rows,
                        "    - [All {count}]({})",
                        self.site.section(self.object, part)
                    )?;
                },
                None => {
                    writeln!(self.rows, "    - and {} more", count - shown)?;
                },
            }
        }
        Ok(())
    }

    fn thing(
        &mut self,
        iri: &NamedNode,
        name: &str,
        badge: Option<&str>,
        note: Note,
    ) -> Result<()> {
        write!(self.rows, "    - {name}")?;
        for badge in badge.into_iter().chain(note.badge) {
            write!(self.rows, " {}", code(badge))?;
        }
        let facts = self.site.facts;
        // A sentence is whole: it ends with what the story is for.
        let description = self.site.sentences.get(iri).cloned().or_else(|| {
            facts
                .description(iri)
                .or_else(|| facts.subtitle(iri))
                .map(|text| line(&shortened(text, DESCRIPTION)))
        });
        // Two spaces break the line, and are nothing where a page is cut.
        let why = note.why.map(|why| line(&why));
        for text in description.into_iter().chain(why) {
            write!(self.rows, "  \n      {text}")?;
        }
        self.rows.push('\n');
        Ok(())
    }

    /// A row of plain values; none without any.
    pub(super) fn values(
        &mut self,
        (name, means): (&str, &str),
        values: impl IntoIterator<Item = String>,
    ) {
        let mut values = values.into_iter().peekable();
        if values.peek().is_none() {
            return;
        }
        self.head(name, means);
        for value in values {
            self.rows.push_str("    - ");
            self.rows.push_str(&line(&cell(&value)));
            self.rows.push('\n');
        }
    }

    pub(super) fn is_empty(&self) -> bool { self.rows.is_empty() }

    pub(super) fn write(self, body: &mut String) -> Result<()> {
        if !self.rows.is_empty() {
            body.push_str(&Boundary::Relations.markdown()?);
            body.push_str(&self.rows);
            body.push_str(&Boundary::End.markdown()?);
        }
        Ok(())
    }
}
