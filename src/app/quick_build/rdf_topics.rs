//! The topics of one quick reference page: each vocabulary term under its
//! label, then the file's instances under one "N instances" heading, so the
//! page outline lists the terms and a single entry for the instances.
use {
    super::{
        quads::quad,
        rdf_page_limits::{PageBudget, RdfPageLimits},
        rdf_sources::RdfSource,
    },
    anyhow::Result,
    grapharch_core::{
        class_diagram::ClassDiagrams,
        dataset::{Dataset, identity},
        namespace::term,
        plain_text::PlainText,
        stable_route::TermAnchors,
        writer::{ContributionStream, GraphWriter},
    },
    grapharch_documentor_support::generated_topic::GeneratedTopics,
    grapharch_documentors_vocabulary::{
        AnnotatedTermDocumentor,
        skos::Decoration,
    },
    oxrdf::{Literal, NamedNode},
    std::{
        collections::{BTreeMap, HashSet},
        sync::Arc,
    },
};

/// The heading depth of an instance below the instances heading; the page
/// outline lists headings down to depth three only.
const INSTANCE_DEPTH: u32 = 3;
/// The topic that counts the subjects the page has no room for.
const OMITTED: &str = "omitted-subjects";

pub(super) struct Topics<'a> {
    pub(super) dataset:        &'a Dataset,
    pub(super) writer:         &'a GraphWriter,
    pub(super) project:        &'a NamedNode,
    pub(super) snapshot:       &'a NamedNode,
    pub(super) known:          &'a Arc<HashSet<NamedNode>>,
    pub(super) prefixes:       &'a Arc<BTreeMap<String, String>>,
    pub(super) class_diagrams: &'a ClassDiagrams,
    pub(super) page:           &'a NamedNode,
}

/// One subject and how its topic is arranged on the page.
struct Entry<'a> {
    subject:  &'a NamedNode,
    instance: bool,
}

impl Topics<'_> {
    /// Write the topics of `source` that its page and the website have room
    /// for, in order, and one that counts the others.
    pub(super) async fn write(
        &self,
        stream: &mut ContributionStream,
        source: &RdfSource,
        limits: &mut RdfPageLimits,
    ) -> Result<()> {
        // Order 0 is the ontology summary's, on an ontology's page, and 1
        // that of the omitted subjects.
        let mut order = 2u32;
        let anchors = TermAnchors::new(
            source.model.as_ref().and_then(|(_, root)| root.as_ref()),
            source.terms.iter().chain(&source.instances),
        );
        let generated = GeneratedTopics::begin(
            stream,
            self.project.as_str(),
            "urn:grapharch:quick-rdf-instances",
            &source.relative,
            self.snapshot,
        )
        .await?;
        let mut page = PageBudget::default();
        let mut entries = source
            .terms
            .iter()
            .map(|subject| Entry { subject, instance: false })
            .chain(
                source
                    .instances
                    .iter()
                    .map(|subject| Entry { subject, instance: true }),
            );
        let mut shown = 0_usize;
        let mut instances = false;
        while let Some(entry) = entries.next() {
            let refused = match limits.exhausted(&page) {
                Some(limit) => Some(limit),
                None => {
                    let documentor = self.documentor(&entry, &anchors)?;
                    let topic = documentor.topic().await?;
                    match limits.admit(&mut page, topic.bytes()) {
                        Err(limit) => Some(limit),
                        Ok(()) => {
                            if entry.instance && !instances {
                                instances = true;
                                self.instances(
                                    stream,
                                    &generated,
                                    source.instances.len(),
                                    order,
                                )
                                .await?;
                                order += 1;
                            }
                            topic.write(self.writer).await?;
                            self.place(stream, &documentor, &entry, order)
                                .await?;
                            order += 1;
                            shown += 1;
                            None
                        },
                    }
                },
            };
            let Some(limit) = refused else {
                continue;
            };
            // bounded: the subjects of one RDF source.
            let omitted: Vec<NamedNode> = std::iter::once(entry)
                .chain(entries)
                .map(|entry| entry.subject.clone())
                .collect();
            let (count, are) = match omitted.len() {
                1 => ("1 subject".to_owned(), "is"),
                count => (format!("{count} subjects"), "are"),
            };
            generated
                .add(
                    stream,
                    self.page,
                    OMITTED,
                    &format!(
                        "## {count} {are} not shown\n\n{} has {} subjects, \
                         and this page documents {shown} of them: {limit}.\n",
                        PlainText::new(&source.relative).cell(),
                        shown + omitted.len(),
                    ),
                    1,
                )
                .await?;
            limits.omit(
                &source.relative,
                limit,
                shown,
                generated.fragment(self.page, OMITTED),
                omitted.len(),
                omitted
                    .into_iter()
                    .filter(|subject| self.known.contains(subject)),
            );
            break;
        }
        Ok(())
    }

    async fn instances(
        &self,
        stream: &mut ContributionStream,
        generated: &GeneratedTopics,
        count: usize,
        order: u32,
    ) -> Result<()> {
        generated
            .add(
                stream,
                self.page,
                "instances",
                &format!(
                    "## {count} {}\n",
                    if count == 1 { "instance" } else { "instances" }
                ),
                order,
            )
            .await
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
            "en",
            self.prefixes.clone(),
            self.known.clone(),
        )?
        .with_class_diagrams(self.class_diagrams.clone())
        .with_source_annotations()
        .with_label_heading()
        .with_term_anchor(
            anchors
                .get(subject)
                .expect("every documented subject is anchored")
                .as_str(),
        );
        Ok(if entry.instance {
            documentor.with_arrangement(Decoration {
                depth: Some(INSTANCE_DEPTH),
                ..Decoration::default()
            })
        } else {
            documentor
        })
    }

    /// Place the subject's topic on the page at `order`.
    async fn place(
        &self,
        stream: &mut ContributionStream,
        documentor: &AnnotatedTermDocumentor,
        entry: &Entry<'_>,
        order: u32,
    ) -> Result<()> {
        let subject = entry.subject;
        let fragment = documentor.fragment_id();
        let topic = identity("quick-rdf-topic", &[
            self.page.as_str(),
            subject.as_str(),
        ]);
        for q in [
            quad(self.page, "topic", topic.clone()),
            quad(&topic, "fragment", fragment.clone()),
            quad(&fragment, "partOf", self.page.clone()),
            quad(&fragment, "order", Literal::from(order)),
            quad(&topic, "type", term("Topic")),
        ] {
            stream.write(q).await?;
        }
        // Scope follows the real documented subject, not a synthetic class
        // assertion.
        stream
            .write(quad(
                &identity("quick-scope", &[self.project.as_str()]),
                "include",
                subject.clone(),
            ))
            .await?;
        Ok(())
    }
}
