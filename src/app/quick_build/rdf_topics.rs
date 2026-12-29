//! The topics of one quick reference page: each vocabulary term under its
//! label, then the file's instances under one "N instances" heading, so the
//! page outline lists the terms and a single entry for the instances.
use {
    super::{
        foreign_terms::ForeignTerms,
        page_measure::Measure,
        rdf_page::{LANGUAGE, PageHome, RdfPage, ShownSubject},
        rdf_page_limits::RdfPageLimits,
        rdf_page_writer::PageWriter,
        rdf_sources::RdfSource,
    },
    anyhow::Result,
    grapharch_class_diagram::ClassDiagrams,
    grapharch_core::{
        dataset::Dataset,
        stable_route::TermAnchors,
        subject_limit::SubjectLimit,
        writer::GraphWriter,
    },
    grapharch_documentors_things::ThingPages,
    grapharch_documentors_vocabulary::{
        AnnotatedTermDocumentor,
        skos::Decoration,
    },
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, HashSet},
        sync::Arc,
    },
};

/// The heading depth of an instance below the instances heading; the page
/// outline lists headings down to depth three only.
const INSTANCE_DEPTH: u32 = 3;

pub(super) struct Topics<'a> {
    pub(super) dataset:        &'a Dataset,
    pub(super) writer:         &'a GraphWriter,
    pub(super) project:        &'a NamedNode,
    pub(super) snapshot:       &'a NamedNode,
    pub(super) known:          &'a Arc<HashSet<NamedNode>>,
    pub(super) foreign:        &'a ForeignTerms,
    pub(super) prefixes:       &'a Arc<BTreeMap<String, String>>,
    pub(super) class_diagrams: &'a ClassDiagrams,
    pub(super) home:           &'a PageHome,
    /// The instances with a page of their own.
    pub(super) things:         &'a ThingPages,
}

/// One subject and how its topic is arranged on the page.
struct Entry<'a> {
    subject:  &'a NamedNode,
    instance: bool,
}

impl Topics<'_> {
    /// Write the topics of `source` that its pages and the website have room
    /// for, in order, and the pages that show them and count the others.
    pub(super) async fn write(
        &self,
        source: &RdfSource,
        limits: &mut RdfPageLimits,
    ) -> Result<()> {
        let anchors = TermAnchors::new(
            source.model.as_ref().and_then(|(_, root)| root.as_ref()),
            source.terms.iter().chain(&source.instances),
        );
        let mut page = RdfPage::new(
            source.relative.clone(),
            self.home.clone(),
            source.instances.len() +
                source
                    .repeated
                    .iter()
                    .filter(|instance| self.things.has(instance))
                    .count(),
        )
        .with_things(
            self.things.list(source.all_instances(), source.directory()),
        );
        let mut entries = source
            .terms
            .iter()
            .map(|subject| Entry { subject, instance: false })
            .chain(
                source
                    .instances
                    .iter()
                    .filter(|instance| {
                        !self.things.has(instance) &&
                            !self.things.crowded_out(instance)
                    })
                    .map(|subject| Entry { subject, instance: true }),
            );
        while let Some(entry) = entries.next() {
            let refused = match limits.exhausted(&page, entry.instance) {
                Some(limit) => Some(limit),
                None => {
                    let documentor = self
                        .documentor(&entry, &anchors)?
                        .with_source_file(&source.relative);
                    let topic = documentor.topic().await?;
                    let shown = ShownSubject {
                        subject:  entry.subject.clone(),
                        label:    topic.heading().to_owned(),
                        anchor:   Self::anchor(&anchors, entry.subject)
                            .to_owned(),
                        size:     topic.size(),
                        instance: entry.instance,
                    };
                    match limits.admit(&mut page, shown) {
                        Err(limit) => Some(limit),
                        Ok(()) => {
                            topic.write(self.writer).await?;
                            None
                        },
                    }
                },
            };
            if let Some(limit) = refused {
                page.leave_out(
                    limit,
                    std::iter::once(entry)
                        .chain(entries)
                        .map(|entry| entry.subject.clone()),
                );
                break;
            }
        }
        // They would take the room of the subjects of later files.
        let mut crowded = source
            .instances
            .iter()
            .filter(|instance| self.things.crowded_out(instance))
            .cloned()
            .peekable();
        if crowded.peek().is_some() {
            page.leave_out(SubjectLimit::Website, crowded);
        }
        let pages = PageWriter {
            writer:   self.writer,
            project:  self.project,
            snapshot: self.snapshot,
            linked:   self.known,
        };
        // The size of the page's other content is not known yet.
        for subject in page.arrange(Measure::default(), self.known) {
            pages.remove(self.dataset, &subject).await?;
        }
        pages.write(&page).await?;
        limits.keep(page);
        Ok(())
    }

    fn anchor<'b>(anchors: &'b TermAnchors, subject: &NamedNode) -> &'b str {
        anchors
            .get(subject)
            .expect("every documented subject is anchored")
            .as_str()
    }

    fn documentor(
        &self,
        entry: &Entry<'_>,
        anchors: &TermAnchors,
    ) -> Result<AnnotatedTermDocumentor> {
        let subject = entry.subject;
        let documentor = AnnotatedTermDocumentor::new(
            self.dataset.clone(),
            self.snapshot.clone(),
            self.project.as_str(),
            subject.clone(),
            LANGUAGE,
            self.prefixes.clone(),
            self.known.clone(),
        )?
        .with_class_diagrams(self.class_diagrams.clone())
        .with_source_annotations()
        .with_label_heading()
        .with_names(self.things.names().clone())
        .with_term_anchor(Self::anchor(anchors, subject));
        let documentor = if self.foreign.contains(subject) {
            documentor.with_foreign_term()
        } else {
            documentor
        };
        Ok(if entry.instance {
            documentor.with_arrangement(Decoration {
                depth: Some(INSTANCE_DEPTH),
                ..Decoration::default()
            })
        } else {
            documentor
        })
    }
}
