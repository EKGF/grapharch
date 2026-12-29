//! The Markdown of one term's topic, composed within the size one fragment
//! may have: parts and rows that do not fit are left out and counted.
use grapharch_core::anonymous_order::{MAX_DEPTH, MAX_FACTS};

/// Room kept for the line that counts the facts not shown.
const NOTE_BYTES: usize = 512;
/// The longest heading of a topic that does not fit whole.
const HEADING_CHARS: usize = 200;
/// How a row links to a query section of its topic.
const QUERY_LINK: &str = "](#sparql-query-";
const TABLE_HEAD: &str = "| RDF predicate | Value |\n| --- | --- |\n";

/// How a note names a section that is left out.
const SUMMARY: &str = "the summary";
const DEFINITION: &str = "the definitions";
const NOTES: &str = "the notes";
const EXAMPLES: &str = "the examples";
const QUERIES: &str = "the SPARQL queries";
const DIAGRAM: &str = "the diagrams";
const RELATED: &str = "the related terms";
const REFERRERS: &str = "the references to it";
const DETAILS: &str = "the table details";
const IDENTIFIER: &str = "the full identifiers";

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

/// What a topic does not show: facts, which are counted, and sections that
/// are derived from facts or from other subjects, which are named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OmittedFacts {
    pub(crate) omitted:  usize,
    pub(crate) stated:   usize,
    // bounded: one name per section of a topic.
    pub(crate) sections: Vec<&'static str>,
}

impl OmittedFacts {
    pub(crate) const CODE: &'static str = "rdf-subject-too-many-facts";

    /// The sentence the topic and the quality issue share.
    pub(crate) fn sentence(&self) -> String {
        let facts = (self.omitted > 0)
            .then(|| format!("{} of {} facts", self.omitted, self.stated));
        // bounded: the facts and one name per section.
        let parts: Vec<_> = facts
            .into_iter()
            .chain(self.sections.iter().map(|name| (*name).to_owned()))
            .collect();
        format!(
            "{} {} not shown",
            parts.join(" and "),
            if parts.len() == 1 &&
                (self.omitted == 1 || self.sections == [SUMMARY])
            {
                "is"
            } else {
                "are"
            }
        )
    }

    fn is_empty(&self) -> bool { self.omitted == 0 && self.sections.is_empty() }

    /// Why a topic with `room` leaves something out.
    pub(crate) fn limits(room: usize) -> String {
        format!(
            "one subject shows at most {MAX_FACTS} facts, nested at most \
             {MAX_DEPTH} deep, and {} KiB of text",
            room / 1024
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
    /// What refers to the subject: other subjects state it.
    pub(crate) referrers:  String,
    pub(crate) examples:   Part,
}

impl TermBody {
    /// The topic's Markdown, in at most `room` bytes. `unread` facts of the
    /// `stated` ones never reached a part or row.
    pub(crate) fn compose(
        mut self,
        room: usize,
        stated: usize,
        unread: usize,
    ) -> (String, Option<OmittedFacts>) {
        if unread == 0 && self.bytes() <= room {
            return (self.markdown(""), None);
        }
        let mut left_out =
            OmittedFacts { omitted: unread, stated, sections: Vec::new() };
        if self.heading.chars().count() > HEADING_CHARS {
            self.heading =
                self.heading.chars().take(HEADING_CHARS).collect::<String>() +
                    "…";
        }
        if self.subject.len() > room / 2 {
            self.subject.clear();
            left_out.sections.push(IDENTIFIER);
        }
        let limit = room;
        let mut room = Room(room.saturating_sub(NOTE_BYTES));
        room.take(
            self.marks.len() +
                self.heading.len() +
                self.anchor.len() +
                self.gaps.len() +
                self.subject.len() +
                TABLE_HEAD.len() +
                16,
        );
        for (name, part) in [
            (SUMMARY, &mut self.summary),
            (DEFINITION, &mut self.definition),
            (NOTES, &mut self.notes),
            (EXAMPLES, &mut self.examples),
        ] {
            if !room.take(part.text.len()) {
                left_out.omitted += part.facts;
                if part.facts == 0 {
                    left_out.sections.push(name);
                }
                part.text.clear();
            }
        }
        for (name, text) in [
            (QUERIES, &mut self.queries),
            (DIAGRAM, &mut self.diagram),
            (RELATED, &mut self.extra),
        ] {
            if !room.take(text.len()) {
                left_out.sections.push(name);
                text.clear();
            }
        }
        let queries = !self.queries.is_empty();
        self.rows.retain(|row| {
            // A row that leads to a query left out shows nothing.
            let kept = (queries || !row.text.contains(QUERY_LINK)) &&
                room.take(row.text.len() + 1);
            if !kept && row.fact {
                left_out.omitted += 1;
            } else if !kept && !left_out.sections.contains(&DETAILS) {
                left_out.sections.push(DETAILS);
            }
            kept
        });
        // What others state has the room that the subject's own facts leave.
        if !room.take(self.referrers.len()) {
            left_out.sections.push(REFERRERS);
            self.referrers.clear();
        }
        // A shortened heading alone omits the rest of a label, which the
        // label's own row shows.
        if left_out.is_empty() {
            return (self.markdown(""), None);
        }
        let note = format!(
            "\n**{}:** {}.\n",
            left_out.sentence(),
            OmittedFacts::limits(limit)
        );
        (self.markdown(&note), Some(left_out))
    }

    fn bytes(&self) -> usize { self.markdown("").len() }

    fn markdown(&self, note: &str) -> String {
        // bounded: checked against the room by the caller.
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
            &self.referrers,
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
    use {
        super::{OmittedFacts, Part, Row, TermBody},
        grapharch_core::limits::FRAGMENT_BYTES,
    };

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
            referrers: String::new(),
            examples: Part::default(),
        }
    }

    fn row(text: impl Into<String>) -> Row {
        Row { text: text.into(), fact: true }
    }

    #[test]
    fn a_topic_that_fits_is_unchanged() {
        let (text, omitted) = body("A berth.".into(), vec![row("| a | b |")])
            .compose(FRAGMENT_BYTES, 2, 0);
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
        let (text, omitted) = large.compose(FRAGMENT_BYTES, 9, 4);
        assert_eq!(
            omitted,
            Some(OmittedFacts {
                omitted:  7,
                stated:   9,
                sections: vec!["the SPARQL queries"],
            })
        );
        assert!(text.len() <= FRAGMENT_BYTES);
        assert!(text.contains("| small | first |\n| small | last |\n"));
        assert!(
            text.contains("7 of 9 facts and the SPARQL queries are not shown")
        );
        assert!(!text.contains("sparql-query"));
    }

    #[test]
    fn a_section_left_out_is_reported_when_every_fact_is_shown() {
        for section in ["the diagrams", "the related terms"] {
            let mut large = body("A berth.".into(), vec![row("| a | b |")]);
            let text = "w".repeat(300 * 1024);
            if section == "the diagrams" {
                large.diagram = text;
            } else {
                large.extra = text;
            }
            let (text, omitted) = large.compose(FRAGMENT_BYTES, 2, 0);
            let omitted = omitted.expect("the section is reported");
            assert_eq!(omitted.omitted, 0);
            assert_eq!(omitted.sections, [section]);
            assert!(text.contains(&format!("**{section} are not shown:**")));
            assert!(text.contains("| a | b |"));
        }
    }

    #[test]
    fn own_facts_come_before_what_refers_to_the_subject() {
        let shown = |facts: usize| {
            let rows = (0..facts).map(|fact| row(format!("| f | {fact:04} |")));
            let mut berth = body("A berth.".into(), rows.collect());
            berth.referrers = "r".repeat(1000);
            berth.compose(2048, facts + 1, 0)
        };
        let (text, omitted) = shown(10);
        assert!(
            omitted.is_none() && text.contains("rrr"),
            "{text}"
        );
        let (text, omitted) = shown(80);
        assert!(text.contains("| f | 0079 |") && !text.contains("rrr"));
        assert!(text.contains("**the references to it are not shown:**"));
        assert_eq!(omitted.expect("it is reported").omitted, 0);
        let (text, omitted) = shown(200);
        assert!(text.len() <= 2048 && !text.contains("rrr"));
        assert!(text.contains(" facts and the references to it are not shown"));
        assert!(omitted.is_some_and(|omitted| omitted.omitted > 50));
    }

    #[test]
    fn less_room_shortens_a_topic_and_says_how_much_it_has() {
        let rows = (0..200).map(|fact| row(format!("| f | {fact} |")));
        let (text, omitted) =
            body("A berth.".into(), rows.collect()).compose(2048, 201, 0);
        assert!(text.len() <= 2048, "{}", text.len());
        assert!(text.contains("| f | 0 |") && text.contains("2 KiB of text"));
        assert!(omitted.is_some_and(|omitted| omitted.omitted > 50));
    }
}
