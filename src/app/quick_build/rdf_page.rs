//! What the page of one RDF file shows: its subjects in order, one heading
//! above its instances, and a note that counts the subjects it leaves out.
use {
    super::{page_opening::PageOpening, quads::quad},
    anyhow::Result,
    grapharch_class_diagram::TextSize,
    grapharch_core::{
        dataset::{Dataset, Stage, identity},
        namespace::term,
        plain_text::PlainText,
        site_issue::SiteIssue,
        subject_limit::SubjectLimit,
        writer::{ContributionStream, GraphWriter},
    },
    grapharch_documentor_support::generated_topic::GeneratedTopics,
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    oxrdf::{Literal, NamedNode},
    std::collections::HashSet,
};

/// Who places the subjects on their pages.
const PROCESSOR: &str = "urn:grapharch:quick-rdf-placements";
/// Who writes the heading of the instances and the note.
const TOPICS: &str = "urn:grapharch:quick-rdf-instances";
/// The topic that heads the instances.
const INSTANCES: &str = "instances";
/// The topic that counts the subjects the page has no room for.
const OMITTED: &str = "omitted-subjects";
/// The language of the subjects' topics.
pub(super) const LANGUAGE: &str = "en";

/// One subject a page shows.
#[derive(Debug)]
pub(super) struct ShownSubject {
    pub(super) subject:  NamedNode,
    /// The size of its topic.
    pub(super) size:     TextSize,
    pub(super) instance: bool,
}

/// The page of one RDF file.
#[derive(Debug)]
pub(super) struct RdfPage {
    file:            String,
    pub(super) page: NamedNode,
    /// The instances the file has.
    instances:       usize,
    // bounded: PAGE_ANCHORS.
    shown:           Vec<ShownSubject>,
    /// The size of the topics in `shown`.
    size:            TextSize,
    // bounded: the subjects of one RDF source.
    omitted:         Vec<NamedNode>,
    /// The limit that decides how many subjects are shown.
    limit:           Option<SubjectLimit>,
}

impl RdfPage {
    pub(super) fn new(file: String, page: NamedNode, instances: usize) -> Self {
        Self {
            file,
            page,
            instances,
            shown: Vec::new(),
            size: TextSize::default(),
            omitted: Vec::new(),
            limit: None,
        }
    }

    pub(super) fn show(&mut self, subject: ShownSubject) {
        self.size += subject.size;
        self.shown.push(subject);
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
        self.size = self.shown.iter().map(|shown| shown.size).sum();
        // The latest limit leaves the least room, so it decides the count.
        self.limit = Some(limit);
        self.omitted.push(last.subject.clone());
        Some(last.subject)
    }

    /// The subjects the page shows.
    pub(super) fn subjects(&self) -> usize { self.shown.len() }

    /// The size of the page's subjects, their heading and the note.
    pub(super) fn size(&self) -> TextSize {
        [self.heading(), self.note()]
            .into_iter()
            .flatten()
            .map(|text| TextSize::of(&text))
            .chain([self.size])
            .sum()
    }

    /// The fragments of the page's subjects, their heading and the note.
    pub(super) fn entries(&self) -> usize {
        self.shown.len() +
            usize::from(self.heads_instances()) +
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
            .chain([INSTANCES, OMITTED].map(|key| {
                GeneratedTopics::fragment_identity(TOPICS, &self.page, key)
            }))
    }

    fn heads_instances(&self) -> bool {
        // The instances follow the terms.
        self.shown.last().is_some_and(|shown| shown.instance)
    }

    fn heading(&self) -> Option<String> {
        self.heads_instances().then(|| {
            format!(
                "## {} {}\n",
                self.instances,
                if self.instances == 1 {
                    "instance"
                } else {
                    "instances"
                }
            )
        })
    }

    fn note(&self) -> Option<String> {
        let limit = self.limit?;
        let (count, are) = match self.omitted.len() {
            1 => ("1 subject".to_owned(), "is"),
            count => (format!("{count} subjects"), "are"),
        };
        Some(format!(
            "## {count} {are} not shown\n\n{} has {} subjects, and this page \
             documents {} of them: {limit}.\n",
            PlainText::new(&self.file).cell(),
            self.shown.len() + self.omitted.len(),
            self.shown.len(),
        ))
    }

    /// The quality issue of the subjects the page leaves out.
    pub(super) fn issue(&self) -> Option<SiteIssue> {
        Some(SiteIssue::OmittedSubjects {
            file:    self.file.clone(),
            limit:   self.limit?,
            shown:   self.shown.len(),
            omitted: self.omitted.len(),
        })
    }
}

/// Writes what the pages of one website show.
pub(super) struct PageWriter<'a> {
    pub(super) writer:   &'a GraphWriter,
    pub(super) project:  &'a NamedNode,
    pub(super) snapshot: &'a NamedNode,
    /// The subjects links lead to.
    pub(super) linked:   &'a HashSet<NamedNode>,
}

impl PageWriter<'_> {
    /// Write what `page` shows, in place of what it showed before.
    pub(super) async fn write(&self, page: &RdfPage) -> Result<()> {
        let mut stream = self
            .writer
            .begin_stage(
                self.project.as_str(),
                PROCESSOR,
                &page.file,
                &format!("{}:{}", self.snapshot.as_str(), page.shown.len()),
                Stage::Document,
            )
            .await?;
        if let Err(error) = self.contribute(&mut stream, page).await {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }

    async fn contribute(
        &self,
        stream: &mut ContributionStream,
        page: &RdfPage,
    ) -> Result<()> {
        let generated = GeneratedTopics::begin(
            stream,
            self.project.as_str(),
            TOPICS,
            &page.file,
            self.snapshot,
        )
        .await?;
        if let Some(note) = page.note() {
            generated
                .add(
                    stream,
                    &page.page,
                    OMITTED,
                    &note,
                    PageOpening::OmittedSubjects.order(),
                )
                .await?;
            let fragment = generated.fragment(&page.page, OMITTED);
            for subject in page
                .omitted
                .iter()
                .filter(|subject| self.linked.contains(*subject))
            {
                stream
                    .write(quad(&fragment, "omittedSubject", subject.clone()))
                    .await?;
            }
        }
        let mut orders = PageOpening::TERMS..;
        let mut heading = page.heading();
        for shown in &page.shown {
            if shown.instance &&
                let Some(heading) = heading.take()
            {
                let order = orders.next().expect("a page is bounded");
                generated
                    .add(stream, &page.page, INSTANCES, &heading, order)
                    .await?;
            }
            let order = orders.next().expect("a page is bounded");
            self.place(stream, page, &shown.subject, order).await?;
        }
        Ok(())
    }

    /// Place the subject's topic on the page at `order`.
    async fn place(
        &self,
        stream: &mut ContributionStream,
        page: &RdfPage,
        subject: &NamedNode,
        order: u32,
    ) -> Result<()> {
        let page = &page.page;
        let fragment = AnnotatedTermDocumentor::fragment_identity(
            self.project,
            subject,
            LANGUAGE,
        );
        let topic = identity("quick-rdf-topic", &[
            page.as_str(),
            subject.as_str(),
        ]);
        for q in [
            quad(page, "topic", topic.clone()),
            quad(&topic, "fragment", fragment.clone()),
            quad(&fragment, "partOf", page.clone()),
            quad(&fragment, "order", Literal::from(order)),
            quad(&topic, "type", term("Topic")),
            // Scope follows the real documented subject, not a synthetic
            // class assertion.
            quad(
                &identity("quick-scope", &[self.project.as_str()]),
                "include",
                subject.clone(),
            ),
        ] {
            stream.write(q).await?;
        }
        Ok(())
    }

    /// Remove the topic of `subject`, which no page shows any more.
    pub(super) async fn remove(
        &self,
        dataset: &Dataset,
        subject: &NamedNode,
    ) -> Result<()> {
        dataset
            .remove(
                self.project.as_str(),
                AnnotatedTermDocumentor::processor_identity(
                    self.project.as_str(),
                    LANGUAGE,
                )
                .as_str(),
                subject.as_str(),
            )
            .await
    }
}
