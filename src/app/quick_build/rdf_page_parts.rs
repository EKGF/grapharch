//! How the subjects of one RDF file are divided over pages. A file whose
//! terms fit has one page. Otherwise the terms follow on pages beneath the
//! file's page, which lists them all: the address of a term on the file's
//! page stays the same when a new term moves others to another page.
use {
    super::{page_measure::Measure, rdf_page::ShownSubject},
    grapharch_class_diagram::TextSize,
    grapharch_core::{
        anchor,
        limits::{PAGE_ANCHORS, PAGE_CONTENT_BYTES, PAGE_SUBJECTS},
        plain_text::PlainText,
        subject_limit::SubjectLimit,
    },
    oxrdf::NamedNode,
    std::{collections::HashSet, ops::Range},
};

/// Room on each page for a heading or a sentence of its own.
const OWN_TEXT: usize = 1024;

/// One page beneath the file's page, with the subjects it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Part {
    pub(super) subjects:  Range<usize>,
    pub(super) instances: bool,
}

/// The pages beneath a file's page, in order; none when the file's page
/// shows every subject itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Parts(Vec<Part>); // bounded: one per page of subjects.

/// The list of a file's terms on the file's page.
#[derive(Clone, Debug)]
pub(super) struct TermList {
    pub(super) text:     String,
    pub(super) listed:   usize,
    /// The terms the list has no room for.
    pub(super) unlisted: usize,
}

impl Parts {
    /// Whether the terms among `shown` fit on one page beside `other`.
    pub(super) fn terms_fit(shown: &[ShownSubject], other: Measure) -> bool {
        let terms = Self::terms(shown);
        terms + other.anchors <= PAGE_SUBJECTS &&
            Self::fits(&shown[..terms], other.size)
    }

    /// How many of `shown` are terms; the instances follow them.
    fn terms(shown: &[ShownSubject]) -> usize {
        shown.partition_point(|shown| !shown.instance)
    }

    fn fits(subjects: &[ShownSubject], other: TextSize) -> bool {
        let size: TextSize = subjects.iter().map(|shown| shown.size).sum();
        (size + other + OWN_TEXT.into()).fits_page()
    }

    /// Divide `shown`. All instances share one page, so the last of them can
    /// have no room; the limit that refuses them comes with their number.
    pub(super) fn divide(
        shown: &[ShownSubject],
    ) -> (Self, Option<(SubjectLimit, usize)>) {
        let terms = Self::terms(shown);
        let mut parts = Vec::new();
        let mut start = 0;
        while start < terms {
            let end = start + Self::room(&shown[start..terms]).0;
            parts.push(Part { subjects: start..end, instances: false });
            start = end;
        }
        let instances = &shown[terms..];
        let (room, limit) = Self::room(instances);
        if room > 0 {
            parts
                .push(Part { subjects: terms..terms + room, instances: true });
        }
        let refused = limit.map(|limit| (limit, instances.len() - room));
        (Self(parts), refused)
    }

    /// How many of the first `subjects` one page of their own shows, and the
    /// limit that refuses the next.
    fn room(subjects: &[ShownSubject]) -> (usize, Option<SubjectLimit>) {
        let mut size = TextSize::from(OWN_TEXT);
        for (index, shown) in subjects.iter().enumerate() {
            if index == PAGE_SUBJECTS {
                return (index, Some(SubjectLimit::PageSubjects));
            }
            size += shown.size;
            // One topic always fits, so every page shows at least one.
            if index > 0 && !size.fits_page() {
                return (index, Some(SubjectLimit::PageBytes));
            }
        }
        (subjects.len(), None)
    }

    pub(super) fn is_divided(&self) -> bool { !self.0.is_empty() }

    pub(super) fn iter(&self) -> impl Iterator<Item = &Part> { self.0.iter() }

    /// The title of part `index` of a page called `title`.
    pub(super) fn title(&self, index: usize, title: &str) -> String {
        if self.0[index].instances {
            return format!("{title}: instances");
        }
        let terms = self.0.iter().filter(|part| !part.instances).count();
        format!("{title}: terms, part {} of {terms}", index + 1)
    }

    /// The folder of part `index` beneath the file's page.
    pub(super) fn folder(&self, index: usize) -> String {
        if self.0[index].instances {
            "instances/".to_owned()
        } else {
            format!("terms-{}/", index + 1)
        }
    }

    /// The list on the file's page. Each name has the anchor that its term
    /// has on its own page, and links to it there.
    pub(super) fn list(
        &self,
        file: &str,
        shown: &[ShownSubject],
        linked: &HashSet<NamedNode>,
        other: Measure,
    ) -> TermList {
        let terms = Self::terms(shown);
        let mut list = format!(
            "## {terms} terms\n\nThe terms of {} are on {} pages. Each name \
             leads to its term.\n\n",
            PlainText::new(file).cell(),
            self.0.iter().filter(|part| !part.instances).count(),
        );
        let anchors = PAGE_ANCHORS.saturating_sub(other.anchors);
        let room =
            PAGE_CONTENT_BYTES.saturating_sub(other.size.shown + OWN_TEXT);
        let mut listed = 0;
        for shown in &shown[..terms] {
            let name = PlainText::new(&shown.label).cell();
            let name = if linked.contains(&shown.subject) {
                format!("[{name}](<{}>)", shown.subject.as_str())
            } else {
                name
            };
            let item =
                format!("- []({}{}){name}\n", anchor::PREFIX, shown.anchor);
            if listed == anchors || list.len() + item.len() > room {
                break;
            }
            list.push_str(&item);
            listed += 1;
        }
        if listed < terms {
            list.push_str(&format!(
                "\nThis list has no room for the other {} terms, which are on \
                 the last pages.\n",
                terms - listed
            ));
        }
        TermList { text: list, listed, unlisted: terms - listed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subjects(
        terms: usize,
        instances: usize,
        bytes: usize,
    ) -> Vec<ShownSubject> {
        (0..terms + instances)
            .map(|number| {
                ShownSubject {
                    subject:  NamedNode::new_unchecked(format!(
                        "https://example.org/v#B{number}"
                    )),
                    label:    format!("Berth {number}"),
                    anchor:   format!("term:B{number}"),
                    size:     bytes.into(),
                    instance: number >= terms,
                }
            })
            .collect()
    }

    #[test]
    fn every_term_is_on_exactly_one_page() {
        let shown = subjects(2500, 3, 1);
        assert!(!Parts::terms_fit(&shown, Measure::default()));
        let (parts, refused) = Parts::divide(&shown);
        assert_eq!(refused, None);
        let ranges: Vec<_> =
            parts.iter().map(|part| part.subjects.clone()).collect();
        assert_eq!(ranges, [
            0..1024,
            1024..2048,
            2048..2500,
            2500..2503
        ]);
        assert_eq!(
            parts.title(1, "Harbour"),
            "Harbour: terms, part 2 of 3"
        );
        assert_eq!(parts.folder(1), "terms-2/");
        assert_eq!(parts.title(3, "Harbour"), "Harbour: instances");
    }

    #[test]
    fn a_page_is_filled_up_to_its_text() {
        let shown = subjects(5, 0, PAGE_CONTENT_BYTES / 3);
        let (parts, _) = Parts::divide(&shown);
        assert!(parts.iter().all(|part| part.subjects.len() <= 2));
        assert_eq!(parts.iter().count(), 3);
    }

    #[test]
    fn instances_without_room_are_counted() {
        let shown = subjects(1, 1030, 1);
        assert_eq!(
            Parts::divide(&shown).1,
            Some((SubjectLimit::PageSubjects, 6))
        );
    }

    #[test]
    fn the_list_keeps_the_address_of_each_term() {
        let shown = subjects(2000, 0, 1);
        let linked = HashSet::from([shown[0].subject.clone()]);
        let (parts, _) = Parts::divide(&shown);
        let list =
            parts.list("harbour.ttl", &shown, &linked, Measure::default());
        assert_eq!((list.listed, list.unlisted), (2000, 0));
        let list = list.text;
        assert!(list.contains(
            "- [](urn:grapharch:anchor:term:B0)[Berth 0](<https://example.org/v#B0>)\n"
        ));
        assert!(
            list.contains("- [](urn:grapharch:anchor:term:B1999)Berth 1999\n")
        );
        assert!(!list.contains("no room"));
    }

    #[test]
    fn a_list_without_room_counts_the_terms_it_leaves_out() {
        let shown = subjects(PAGE_ANCHORS + 5, 0, 1);
        let (parts, _) = Parts::divide(&shown);
        assert_eq!(
            parts.iter().map(|part| part.subjects.len()).sum::<usize>(),
            shown.len()
        );
        let list = parts.list(
            "harbour.ttl",
            &shown,
            &HashSet::new(),
            Measure::default(),
        );
        assert_eq!((list.listed, list.unlisted), (PAGE_ANCHORS, 5));
        assert!(list.text.contains("no room for the other 5 terms"));
    }
}
