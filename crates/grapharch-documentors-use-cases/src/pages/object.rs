//! One thing with a page of its own, whatever its kind.
use {
    super::{
        issues::Issues,
        kind::{Kind, Part},
        rail::Entry,
        site::Site,
        text::cell,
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
    fn heading(&self, site: &Site<'_>) -> String {
        let mut body = format!("# {}\n\n", cell(&self.title));
        if let Some(lead) = self.lead(site) {
            body.push_str(&lead);
            body.push_str("\n\n");
        }
        body
    }

    /// One short text that says what it is: its subtitle, or the start of
    /// its description. A use case's description is in its overview.
    pub(super) fn lead(&self, site: &Site<'_>) -> Option<String> {
        site.facts.subtitle(&self.iri).map(cell).or_else(|| {
            (self.kind != Kind::UseCase)
                .then(|| site.facts.description(&self.iri))
                .flatten()
                .map(super::text::summary)
        })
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
        let mut body = self.object().heading(self.site());
        for part in parts {
            writeln!(body, "## {}\n", part.label())?;
            self.write(*part, route, &mut body, issues)?;
            if !body.ends_with("\n\n") {
                body.push('\n');
            }
        }
        Ok(body)
    }
}
