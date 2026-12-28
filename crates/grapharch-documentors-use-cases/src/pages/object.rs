//! One thing with a page of its own, whatever its kind.
use {
    super::{
        issues::Issues,
        kind::{Kind, Part},
        long::{InFull, Long},
        sentence::Sentence,
        site::Site,
        text::{cell, summary},
    },
    anyhow::Result,
    grapharch_documentor_support::object_pages::{
        kind::{ObjectKind, ObjectPart},
        object,
        rail,
    },
    std::fmt::Write,
};

/// A use case, or something that use cases share or have.
pub(super) type Object = object::Object<Kind>;
/// The rail entry of one part of it.
pub(super) type Entry = rail::Entry<Part>;

impl Site<'_> {
    /// The title and the lines beneath it that open every page of a thing.
    fn heading(&self, object: &Object, route: &str, overview: bool) -> String {
        let mut body = format!("# {}\n\n", cell(&object.title));
        // The overview shows the sentence of a story by itself.
        let sentence = (object.kind == Kind::Story && !overview)
            .then(|| Sentence::of(self.facts, &object.iri))
            .flatten();
        let lead = sentence
            .map(|sentence| sentence.linked(self, route))
            .or_else(|| self.lead(object));
        if let Some(lead) = lead {
            body.push_str(&lead);
            body.push_str("\n\n");
        }
        if overview &&
            let Some(name) = self.facts.named(&object.iri) &&
            Long(&name).is_too_long()
        {
            let mut full = InFull::default();
            full.add(&name);
            body.push_str(&full.markdown());
        }
        body
    }

    /// One short text that says what it is: its subtitle, or the start of
    /// its description. The descriptions of a use case and of a story are in
    /// their overview.
    pub(super) fn lead(&self, object: &Object) -> Option<String> {
        if let Some(subtitle) = self.facts.subtitle(&object.iri) {
            return Some(cell(subtitle));
        }
        (!matches!(object.kind, Kind::UseCase | Kind::Story))
            .then(|| self.facts.descriptions(&object.iri))?
            .find(|text| !text.trim().is_empty())
            .map(summary)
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
        let mut body = self.site().heading(
            self.object(),
            route,
            parts.contains(&Part::Overview),
        );
        for part in parts {
            writeln!(body, "{}\n", part.heading())?;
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
