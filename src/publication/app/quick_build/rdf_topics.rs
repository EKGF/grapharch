//! The topics of one quick reference page: each vocabulary term under its
//! label, then the file's instances under one "N instances" heading, so the
//! page outline lists the terms and a single entry for the instances.
use {
    super::{quads::quad, rdf_sources::RdfSource},
    crate::publication::{
        core::{
            class_diagram::ClassDiagrams,
            dataset::{Dataset, identity},
            documentor::Documentor,
            namespace::term,
            stable_route::TermAnchors,
            writer::{ContributionStream, GraphWriter},
        },
        documentors::{
            support::generated_topic::GeneratedTopics,
            vocabulary::{AnnotatedTermDocumentor, skos::Decoration},
        },
    },
    anyhow::Result,
    oxrdf::{Literal, NamedNode},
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
    pub(super) prefixes:       &'a Arc<BTreeMap<String, String>>,
    pub(super) class_diagrams: &'a ClassDiagrams,
    pub(super) page:           &'a NamedNode,
}

impl Topics<'_> {
    pub(super) async fn write(
        &self,
        stream: &mut ContributionStream,
        source: &RdfSource,
    ) -> Result<()> {
        // Order 0 is the ontology summary's, on an ontology's page.
        let mut order = 1u32;
        let anchors = TermAnchors::new(
            source.model.as_ref().and_then(|(_, root)| root.as_ref()),
            source.terms.iter().chain(&source.instances),
        );
        for subject in &source.terms {
            self.subject(stream, subject, None, order, &anchors).await?;
            order += 1;
        }
        if source.instances.is_empty() {
            return Ok(());
        }
        let count = source.instances.len();
        let generated = GeneratedTopics::begin(
            stream,
            self.project.as_str(),
            "urn:grapharch:quick-rdf-instances",
            &source.relative,
            self.snapshot,
        )
        .await?;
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
            .await?;
        for subject in &source.instances {
            order += 1;
            self.subject(
                stream,
                subject,
                Some(Decoration {
                    depth: Some(INSTANCE_DEPTH),
                    ..Decoration::default()
                }),
                order,
                &anchors,
            )
            .await?;
        }
        Ok(())
    }

    async fn subject(
        &self,
        stream: &mut ContributionStream,
        subject: &NamedNode,
        arrangement: Option<Decoration>,
        order: u32,
        anchors: &TermAnchors,
    ) -> Result<()> {
        let mut documentor = AnnotatedTermDocumentor::new(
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
        if let Some(arrangement) = arrangement {
            documentor = documentor.with_arrangement(arrangement);
        }
        documentor.document(self.writer).await?;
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
