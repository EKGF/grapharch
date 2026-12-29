//! What the page of one RDF file shows, and the pages beneath it: its
//! subjects in order, one heading above its instances, and a note that counts
//! the subjects it leaves out.
use {
    super::{
        page_measure::Measure,
        rdf_page_parts::{Parts, TermList},
    },
    grapharch_class_diagram::TextSize,
    grapharch_core::{
        dataset::identity,
        limits::PAGE_SUBJECTS,
        plain_text::PlainText,
        site_issue::SiteIssue,
        subject_limit::SubjectLimit,
    },
    grapharch_documentor_support::generated_topic::GeneratedTopics,
    grapharch_documentors_things::FileList,
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    oxrdf::{NamedNode, Term},
    std::collections::HashSet,
};

/// Who writes the heading of the instances and the note.
pub(super) const TOPICS: &str = "urn:grapharch:quick-rdf-instances";
/// The topic that heads the instances.
pub(super) const INSTANCES: &str = "instances";
/// The topic that lists the terms of the pages beneath the file's page.
pub(super) const TERMS: &str = "terms";
/// The topic that counts the subjects the page has no room for.
pub(super) const OMITTED: &str = "omitted-subjects";
/// The language of the subjects' topics.
pub(super) const LANGUAGE: &str = "en";

/// A generated topic: its key and its Markdown.
pub(super) type Generated = (String, String);

/// One subject a page shows.
#[derive(Debug)]
pub(super) struct ShownSubject {
    pub(super) subject:  NamedNode,
    /// Its heading.
    pub(super) label:    String,
    /// Its anchor, on its own page and in the list of the file's page.
    pub(super) anchor:   String,
    /// The size of its topic.
    pub(super) size:     TextSize,
    pub(super) instance: bool,
}

/// Where the page of a file is, for the pages beneath it.
#[derive(Clone, Debug)]
pub(super) struct PageHome {
    pub(super) page:    NamedNode,
    pub(super) title:   String,
    pub(super) route:   String,
    pub(super) section: Option<Term>,
}

/// The page of one RDF file.
#[derive(Debug)]
pub(super) struct RdfPage {
    pub(super) file:    String,
    pub(super) home:    PageHome,
    /// The instances the file describes.
    instances:          usize,
    /// Those that have a page of their own.
    listed:             usize,
    /// The list of them on the file's page, beneath the heading of the
    /// instances.
    // bounded: the parts of one list.
    pub(super) things: Vec<Generated>,
    /// The size of `things`.
    things_size:        TextSize,
    // bounded: the entries of one website.
    pub(super) shown:   Vec<ShownSubject>,
    /// The pages beneath the file's page.
    parts:              Parts,
    /// The list of their terms, on the file's page.
    pub(super) list:    Option<TermList>,
    /// The size of the instances in `shown`.
    instances_size:     TextSize,
    /// The size of the topics in `shown`.
    size:               TextSize,
    // bounded: the subjects of one RDF source.
    pub(super) omitted: Vec<NamedNode>,
    /// The limit that decides how many subjects are shown.
    limit:              Option<SubjectLimit>,
}

impl RdfPage {
    pub(super) fn new(file: String, home: PageHome, instances: usize) -> Self {
        Self {
            file,
            home,
            instances,
            listed: 0,
            things: Vec::new(),
            things_size: TextSize::default(),
            shown: Vec::new(),
            parts: Parts::default(),
            list: None,
            instances_size: TextSize::default(),
            size: TextSize::default(),
            omitted: Vec::new(),
            limit: None,
        }
    }

    /// List the instances that have a page of their own.
    pub(super) fn with_things(mut self, list: Option<FileList>) -> Self {
        let Some(list) = list else {
            return self;
        };
        self.listed = list.instances;
        self.things = list
            .parts
            .into_iter()
            .enumerate()
            .map(|(number, part)| {
                if number == 0 {
                    let heading = Self::instances_heading(self.instances);
                    (INSTANCES.to_owned(), format!("{heading}\n{part}"))
                } else {
                    (format!("{INSTANCES}-{}", number + 1), part)
                }
            })
            .collect(); // bounded: the parts of one list.
        self.things_size =
            self.things.iter().map(|(_, text)| TextSize::of(text)).sum();
        self
    }

    pub(super) fn show(&mut self, subject: ShownSubject) {
        self.size += subject.size;
        if subject.instance {
            self.instances_size += subject.size;
        }
        self.shown.push(subject);
    }

    /// Divide the subjects over the file's page, which also shows `other`,
    /// and pages beneath it when the terms do not fit. Returns the instances
    /// that no page has room for any more.
    pub(super) fn arrange(
        &mut self,
        other: Measure,
        linked: &HashSet<NamedNode>,
    ) -> Vec<NamedNode> {
        let mut removed = Vec::new(); // bounded: `self.shown`.
        self.parts = Parts::default();
        self.list = None;
        // The terms share the file's page with the list of things.
        let beside = Measure {
            size:    other.size + self.things_size,
            anchors: other.anchors,
        };
        if Parts::terms_fit(&self.shown, beside) {
            loop {
                let limit = if self.subjects() + other.anchors > PAGE_SUBJECTS {
                    SubjectLimit::PageSubjects
                } else if !(self.size() + other.size).fits_page() {
                    SubjectLimit::PageBytes
                } else {
                    break;
                };
                let Some(subject) = self.leave_out_last(limit) else {
                    break;
                };
                removed.push(subject);
            }
            return removed;
        }
        let (parts, refused) = Parts::divide(&self.shown);
        if let Some((limit, count)) = refused {
            removed
                .extend((0..count).filter_map(|_| self.leave_out_last(limit)));
        }
        if parts.is_divided() {
            self.list =
                Some(parts.list(&self.file, &self.shown, linked, beside));
        }
        self.parts = parts;
        removed
    }

    /// The pages beneath the file's page.
    pub(super) fn parts(&self) -> &Parts { &self.parts }

    /// Whether the page of the instances is full, whatever the next one.
    pub(super) fn instances_full(&self) -> bool {
        self.shown
            .iter()
            .rev()
            .take_while(|shown| shown.instance)
            .count() >=
            PAGE_SUBJECTS
    }

    /// Whether one page has room for `size` beside the other instances.
    pub(super) fn has_instance_room(&self, size: TextSize) -> bool {
        (self.instances_size + size).fits_page()
    }

    /// The page beneath the file's page with part `index`.
    pub(super) fn part_page(&self, index: usize) -> NamedNode {
        identity("quick-rdf-part", &[
            self.home.page.as_str(),
            &self.parts.folder(index),
        ])
    }

    /// The page that has the heading of the instances.
    fn instances_page(&self) -> NamedNode {
        self.parts
            .iter()
            .position(|part| part.instances)
            .map_or_else(
                || self.home.page.clone(),
                |index| self.part_page(index),
            )
    }

    /// Leave out `subjects`, which follow those shown, because of `limit`.
    pub(super) fn leave_out(
        &mut self,
        limit: SubjectLimit,
        subjects: impl Iterator<Item = NamedNode>,
    ) {
        self.limit = Some(limit);
        self.omitted.extend(subjects);
    }

    /// Leave out the last subject shown, and return it.
    pub(super) fn leave_out_last(
        &mut self,
        limit: SubjectLimit,
    ) -> Option<NamedNode> {
        let last = self.shown.pop()?;
        self.size -= last.size;
        if last.instance {
            self.instances_size -= last.size;
        }
        // The latest limit leaves the least room, so it decides the count.
        self.limit = Some(limit);
        self.omitted.push(last.subject.clone());
        Some(last.subject)
    }

    /// The revision of what the pages show of the file at `snapshot`: pages
    /// that are written again, with less on them, have another one.
    pub(super) fn revision(&self, snapshot: &NamedNode) -> NamedNode {
        let note = self.note().unwrap_or_default();
        let list = self.list.as_ref().map_or("", |list| &list.text);
        let parts = format!("{:?}", self.parts);
        // bounded: what the page holds, and the subjects it leaves out.
        let content: Vec<&str> = [snapshot.as_str(), &note, list, &parts]
            .into_iter()
            .chain(self.things.iter().map(|(_, text)| text.as_str()))
            .chain(self.shown.iter().map(|shown| shown.subject.as_str()))
            .chain(self.omitted.iter().map(NamedNode::as_str))
            .collect();
        identity("quick-rdf-page-revision", &content)
    }

    /// The subjects the file's pages show.
    pub(super) fn subjects(&self) -> usize { self.shown.len() }

    /// The size of the file's subjects, their list, their heading and the
    /// note, on all its pages.
    pub(super) fn size(&self) -> TextSize {
        [self.heading(), self.note()]
            .iter()
            .flatten()
            .chain(self.list.as_ref().map(|list| &list.text))
            .map(|text| TextSize::of(text))
            .chain([self.things_size, self.size])
            .sum()
    }

    /// The fragments of the page's subjects, their heading and the note.
    pub(super) fn entries(&self) -> usize {
        self.shown.len() +
            usize::from(self.heading().is_some()) +
            self.things.len() +
            usize::from(self.list.is_some()) +
            usize::from(self.limit.is_some())
    }

    /// The fragments of the page, those of its subjects and its own.
    pub(super) fn fragments(
        &self,
        project: &NamedNode,
    ) -> impl Iterator<Item = NamedNode> {
        self.shown
            .iter()
            .map(|shown| {
                AnnotatedTermDocumentor::fragment_identity(
                    project,
                    &shown.subject,
                    LANGUAGE,
                )
            })
            .chain(
                [
                    (self.home.page.clone(), TERMS),
                    (self.home.page.clone(), OMITTED),
                    (self.instances_page(), INSTANCES),
                ]
                .map(|(page, key)| {
                    GeneratedTopics::fragment_identity(TOPICS, &page, key)
                }),
            )
            .chain(self.things.iter().map(|(key, _)| {
                GeneratedTopics::fragment_identity(TOPICS, &self.home.page, key)
            }))
    }

    fn instances_heading(count: usize) -> String {
        format!(
            "## {count} {}\n",
            if count == 1 { "instance" } else { "instances" }
        )
    }

    /// The heading of the instances in `shown`, unless the list of things on
    /// the same page has it.
    pub(super) fn heading(&self) -> Option<String> {
        // The instances follow the terms.
        if !self.shown.last().is_some_and(|shown| shown.instance) {
            return None;
        }
        if self.things.is_empty() {
            return Some(Self::instances_heading(self.instances));
        }
        self.parts
            .is_divided()
            .then(|| Self::instances_heading(self.instances - self.listed))
    }

    pub(super) fn note(&self) -> Option<String> {
        let limit = self.limit?;
        let (count, are) = match self.omitted.len() {
            1 => ("1 subject".to_owned(), "is"),
            count => (format!("{count} subjects"), "are"),
        };
        let listed = match self.listed {
            0 => String::new(),
            listed => format!(", {listed} of them on pages of their own"),
        };
        Some(format!(
            "## {count} {are} not shown\n\n{} has {} subjects{listed}, and {} \
             {} of them: {limit}.\n",
            PlainText::new(&self.file).cell(),
            self.shown.len() + self.omitted.len() + self.listed,
            if self.parts.is_divided() {
                "the pages beneath this page document"
            } else {
                "this page documents"
            },
            self.shown.len(),
        ))
    }

    /// The quality issues of what the file's pages leave out.
    pub(super) fn issues(&self) -> Vec<SiteIssue> {
        let omitted = self.limit.map(|limit| {
            SiteIssue::OmittedSubjects {
                file: self.file.clone(),
                limit,
                shown: self.shown.len(),
                omitted: self.omitted.len(),
                listed: self.listed,
            }
        });
        let unlisted =
            self.list
                .as_ref()
                .filter(|list| list.unlisted > 0)
                .map(|list| {
                    SiteIssue::UnlistedTerms {
                        file:     self.file.clone(),
                        listed:   list.listed,
                        unlisted: list.unlisted,
                    }
                });
        omitted.into_iter().chain(unlisted).collect() // bounded: two.
    }
}
