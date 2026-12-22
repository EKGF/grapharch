//! The Markdown of one term's topic, composed within the size one fragment
//! may have: parts and rows that do not fit are left out and counted.
use grapharch_core::{anonymous_order::MAX_FACTS, limits::FRAGMENT_BYTES};

/// Room kept for the line that counts the facts not shown.
const NOTE_BYTES: usize = 512;
/// The longest heading of a topic that does not fit whole.
const HEADING_CHARS: usize = 200;
/// How a row links to a query section of its topic.
const QUERY_LINK: &str = "](#sparql-query-";
const TABLE_HEAD: &str = "| RDF predicate | Value |\n| --- | --- |\n";

/// One optional part of a topic and how many of the term's facts it shows.
#[derive(Default)]
pub(crate) struct Part {
    pub(crate) text:  String,
    pub(crate) facts: usize,
}

impl Part {
    pub(crate) fn new(text: String, facts: usize) -> Self {
        Self { text, facts }
    }
}

/// One row of the predicate table.
pub(crate) struct Row {
    pub(crate) text: String,
    /// Whether the row shows a fact the term states.
    pub(crate) fact: bool,
}

/// The facts of a topic that it does not show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OmittedFacts {
    pub(crate) omitted: usize,
    pub(crate) stated:  usize,
}

impl OmittedFacts {
    pub(crate) const CODE: &'static str = "rdf-subject-too-many-facts";

    /// The sentence the topic and the quality issue share.
    pub(crate) fn sentence(self) -> String {
        format!(
            "{} of {} facts {} not shown",
            self.omitted,
            self.stated,
            if self.omitted == 1 { "is" } else { "are" }
        )
    }

    pub(crate) fn limits() -> String {
        format!(
            "one subject shows at most {MAX_FACTS} facts and {} KiB of text",
            FRAGMENT_BYTES / 1024
        )
    }
}

/// The parts of one topic, in the order they are shown.
pub(crate) struct TermBody {
    /// The Markdown heading marks, such as `###`.
    pub(crate) marks:      String,
    pub(crate) heading:    String,
    pub(crate) anchor:     String,
    pub(crate) summary:    Part,
    pub(crate) definition: Part,
    pub(crate) gaps:       String,
    pub(crate) notes:      Part,
    /// The term's IRI beside the table.
    pub(crate) subject:    String,
    // bounded: MAX_FACTS and the pseudo-row of a missing definition source.
    pub(crate) rows:       Vec<Row>,
    /// The query sections, which rows link to.
    pub(crate) queries:    String,
    pub(crate) diagram:    String,
    pub(crate) extra:      String,
    pub(crate) examples:   Part,
}

impl TermBody {
    /// The topic's Markdown. `unread` facts of the `stated` ones never
    /// reached a part or row.
    pub(crate) fn compose(
        mut self,
        stated: usize,
        unread: usize,
    ) -> (String, Option<OmittedFacts>) {
        if unread == 0 && self.bytes() <= FRAGMENT_BYTES {
            return (self.markdown(""), None);
        }
        let mut omitted = unread;
        if self.heading.chars().count() > HEADING_CHARS {
            self.heading =
                self.heading.chars().take(HEADING_CHARS).collect::<String>() +
                    "…";
        }
        if self.subject.len() > FRAGMENT_BYTES / 2 {
            self.subject.clear();
        }
        let mut room = Room(FRAGMENT_BYTES - NOTE_BYTES);
        room.take(
            self.marks.len() +
                self.heading.len() +
                self.anchor.len() +
                self.gaps.len() +
                self.subject.len() +
                TABLE_HEAD.len() +
                16,
        );
        for part in [
            &mut self.summary,
            &mut self.definition,
            &mut self.notes,
            &mut self.examples,
        ] {
            if !room.take(part.text.len()) {
                omitted += part.facts;
                part.text.clear();
            }
        }
        for text in [&mut self.queries, &mut self.diagram, &mut self.extra] {
            if !room.take(text.len()) {
                text.clear();
            }
        }
        let queries = !self.queries.is_empty();
        self.rows.retain(|row| {
            // A row that leads to a query left out shows nothing.
            let kept = (queries || !row.text.contains(QUERY_LINK)) &&
                room.take(row.text.len() + 1);
            omitted += usize::from(!kept && row.fact);
            kept
        });
        if omitted == 0 {
            return (self.markdown(""), None);
        }
        let facts = OmittedFacts { omitted, stated };
        let note = format!(
            "\n**{}:** {}.\n",
            facts.sentence(),
            OmittedFacts::limits()
        );
        (self.markdown(&note), Some(facts))
    }

    fn bytes(&self) -> usize { self.markdown("").len() }

    fn markdown(&self, note: &str) -> String {
        // bounded: checked against FRAGMENT_BYTES by the caller.
        let mut text = format!(
            "{} {}\n\n{}{}\n\n{}{}\n\n{}\n\n{}",
            self.marks,
            self.heading,
            self.anchor,
            self.summary.text,
            self.definition.text,
            self.gaps,
            self.notes.text,
            self.subject,
        );
        text.push_str(TABLE_HEAD);
        for row in &self.rows {
            text.push_str(&row.text);
            text.push('\n');
        }
        if self.rows.is_empty() {
            text.push('\n');
        }
        for part in [
            note,
            &self.queries,
            &self.diagram,
            &self.extra,
            &self.examples.text,
        ] {
            text.push_str(part);
        }
        text
    }
}

/// The bytes a topic still has room for.
struct Room(usize);

impl Room {
    /// Take `bytes`, or nothing when they do not fit.
    fn take(&mut self, bytes: usize) -> bool {
        match self.0.checked_sub(bytes) {
            Some(left) => {
                self.0 = left;
                true
            },
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FRAGMENT_BYTES, OmittedFacts, Part, Row, TermBody};

    fn body(definition: String, rows: Vec<Row>) -> TermBody {
        TermBody {
            marks: "##".into(),
            heading: "Berth".into(),
            anchor: String::new(),
            summary: Part::default(),
            definition: Part::new(definition, 1),
            gaps: String::new(),
            notes: Part::default(),
            subject: String::new(),
            rows,
            queries: String::new(),
            diagram: String::new(),
            extra: String::new(),
            examples: Part::default(),
        }
    }

    fn row(text: impl Into<String>) -> Row {
        Row { text: text.into(), fact: true }
    }

    #[test]
    fn a_topic_that_fits_is_unchanged() {
        let (text, omitted) =
            body("A berth.".into(), vec![row("| a | b |")]).compose(2, 0);
        assert_eq!(omitted, None);
        assert_eq!(
            text,
            "## Berth\n\n\n\nA berth.\n\n\n\n| RDF predicate | Value |\n| --- \
             | --- |\n| a | b |\n"
        );
    }

    #[test]
    fn what_does_not_fit_is_counted_and_the_rest_is_kept() {
        let rows = vec![
            row("| small | first |"),
            row("x".repeat(FRAGMENT_BYTES)),
            row("| small | last |"),
            row("| ask | [SPARQL ASK query 1](#sparql-query-1) |"),
        ];
        let mut large = body("y".repeat(FRAGMENT_BYTES), rows);
        large.queries = "z".repeat(FRAGMENT_BYTES);
        let (text, omitted) = large.compose(9, 4);
        assert_eq!(
            omitted,
            Some(OmittedFacts { omitted: 7, stated: 9 })
        );
        assert!(text.len() <= FRAGMENT_BYTES);
        assert!(text.contains("| small | first |\n| small | last |\n"));
        assert!(text.contains("7 of 9 facts are not shown"));
        assert!(!text.contains("sparql-query"));
    }
}
