//! One thing with a page of its own, whatever its kind.
use {
    super::{
        issues::Issues,
        kind::{Kind, Part},
        rail::Entry,
        site::Site,
        text::{cell, summary},
        told::Told,
    },
    anyhow::Result,
    grapharch_core::dataset::identity,
    oxrdf::NamedNode,
    std::fmt::Write,
};

/// What the page of a thing needs to know about it.
#[derive(Clone, Debug)]
pub(super) struct Object {
    pub(super) kind:  Kind,
    pub(super) iri:   NamedNode,
    pub(super) title: String,
    /// The kind of thing it is, shown beside its title.
    pub(super) badge: Option<String>,
    pub(super) route: String,
    /// The use case in whose tree its pages are shown.
    pub(super) home:  Option<NamedNode>,
}

impl Object {
    /// The identity of the page of `part`.
    pub(super) fn page(&self, project: &str, part: Part) -> NamedNode {
        Self::page_of(project, self.kind, &self.iri, part)
    }

    pub(super) fn page_of(
        project: &str,
        kind: Kind,
        iri: &NamedNode,
        part: Part,
    ) -> NamedNode {
        identity("use-case-object-page", &[
            project,
            kind.root(),
            iri.as_str(),
            part.segment(),
        ])
    }

    /// The title and the lines beneath it that open every page of a thing.
    fn heading(&self, site: &Site<'_>, overview: bool) -> String {
        let mut body = format!("# {}\n\n", cell(&self.title));
        // The overview shows the sentence that tells a story by itself.
        let lead = self.lead(site).or_else(|| {
            self.told(site)
                .filter(|_| !overview)
                .map(|told| summary(&told.words))
        });
        if let Some(lead) = lead {
            body.push_str(&lead);
            body.push_str("\n\n");
        }
        body
    }

    /// One short text that says what it is: its subtitle, or the start of
    /// its description. A use case's description is in its overview, and so
    /// is the sentence that tells a story.
    pub(super) fn lead(&self, site: &Site<'_>) -> Option<String> {
        if let Some(subtitle) = site.facts.subtitle(&self.iri) {
            return Some(cell(subtitle));
        }
        let told = self.told(site);
        (self.kind != Kind::UseCase)
            .then(|| site.facts.descriptions(&self.iri))?
            .map(|text| {
                told.as_ref()
                    .map_or_else(|| text.to_owned(), |told| told.without(text))
            })
            .find(|text| !text.trim().is_empty())
            .map(|text| summary(&text))
    }

    /// The sentence in which its author tells a story.
    pub(super) fn told(&self, site: &Site<'_>) -> Option<Told> {
        (self.kind == Kind::Story)
            .then(|| Told::of(site.facts, &self.iri))
            .flatten()
    }
}

/// What the pages of one thing say. The rail, the addresses, the heading and
/// the way back are the same for every kind.
pub(super) trait ObjectBody {
    fn object(&self) -> &Object;

    /// What the rail says about `part`.
    fn entry(&self, part: Part) -> Entry;

    /// Add the content of `part` to `body`, for the page at `route`.
    fn write(
        &self,
        part: Part,
        route: &str,
        body: &mut String,
        issues: &mut Issues,
    ) -> Result<()>;

    fn site(&self) -> &Site<'_>;

    /// The rail's entries, in order.
    fn entries(&self) -> Vec<Entry> {
        self.object()
            .kind
            .parts()
            .iter()
            .filter(|part| self.site().tells(self.object().kind, **part))
            .map(|part| self.entry(*part))
            .collect() // bounded: Kind::parts.
    }

    /// The Markdown of the page at `route` that shows `parts`.
    fn markdown(
        &self,
        parts: &[Part],
        route: &str,
        issues: &mut Issues,
    ) -> Result<String> {
        let kind = self.object().kind;
        let mut body = self
            .object()
            .heading(self.site(), parts.contains(&Part::Overview));
        for part in parts {
            writeln!(body, "## {}\n", part.label())?;
            if let Some(about) = part.about(kind) {
                writeln!(body, "{about}\n")?;
            }
            self.write(*part, route, &mut body, issues)?;
            if !body.ends_with("\n\n") {
                body.push('\n');
            }
        }
        Ok(body)
    }
}
