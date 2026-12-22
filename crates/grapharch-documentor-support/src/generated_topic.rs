//! A generated Markdown topic that a documentor adds to a page another
//! documentor owns, such as a file's distribution metadata on its home page.
use {
    anyhow::Result,
    grapharch_core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

/// One contribution's generated topics.
pub struct GeneratedTopics {
    processor:    NamedNode,
    contribution: NamedNode,
    revision:     NamedNode,
}

impl GeneratedTopics {
    /// Declare the contribution that the topics belong to.
    pub async fn begin(
        stream: &mut ContributionStream,
        project: &str,
        processor: &str,
        source: &str,
        revision: &NamedNode,
    ) -> Result<Self> {
        let processor = NamedNode::new(processor)?;
        let contribution = identity("contribution", &[
            project,
            processor.as_str(),
            source,
        ]);
        for (subject, field, object) in [
            (
                &processor,
                "type",
                Term::from(term("DocumentorUse")),
            ),
            (&contribution, "type", term("Contribution").into()),
            (
                &contribution,
                "project",
                NamedNode::new(project)?.into(),
            ),
            (
                &contribution,
                "processor",
                processor.clone().into(),
            ),
            (
                &contribution,
                "source",
                Literal::new_simple_literal(source).into(),
            ),
            (
                &contribution,
                "revision",
                Literal::new_simple_literal(revision.as_str()).into(),
            ),
        ] {
            stream.write(fact(subject, field, object)).await?;
        }
        Ok(Self {
            processor,
            contribution,
            revision: revision.clone(),
        })
    }

    /// The fragment of the topic `key` on `page`.
    pub fn fragment(&self, page: &NamedNode, key: &str) -> NamedNode {
        Self::fragment_identity(self.processor.as_str(), page, key)
    }

    /// The fragment of the topic `key` that `processor` adds to `page`.
    pub fn fragment_identity(
        processor: &str,
        page: &NamedNode,
        key: &str,
    ) -> NamedNode {
        identity("generated-topic-fragment", &[
            Self::topic_identity(processor, page, key).as_str(),
        ])
    }

    fn topic(&self, page: &NamedNode, key: &str) -> NamedNode {
        Self::topic_identity(self.processor.as_str(), page, key)
    }

    fn topic_identity(
        processor: &str,
        page: &NamedNode,
        key: &str,
    ) -> NamedNode {
        identity("generated-topic", &[
            processor,
            page.as_str(),
            key,
        ])
    }

    /// Add a Markdown topic to `page` at `order` among its fragments.
    pub async fn add(
        &self,
        stream: &mut ContributionStream,
        page: &NamedNode,
        key: &str,
        body: &str,
        order: u32,
    ) -> Result<()> {
        self.add_for(stream, page, key, body, order, None).await
    }

    /// Add a topic about a resource with a stable identity.
    pub async fn add_for(
        &self,
        stream: &mut ContributionStream,
        page: &NamedNode,
        key: &str,
        body: &str,
        order: u32,
        subject: Option<&NamedNode>,
    ) -> Result<()> {
        let topic = self.topic(page, key);
        let fragment = self.fragment(page, key);
        for (subject, field, object) in [
            (&page.clone(), "topic", Term::from(topic.clone())),
            (&topic, "type", term("Topic").into()),
            (&topic, "partOf", page.clone().into()),
            (&topic, "fragment", fragment.clone().into()),
            (&fragment, "type", term("Fragment").into()),
            (
                &fragment,
                "subject",
                subject.unwrap_or(&topic).clone().into(),
            ),
            (&fragment, "partOf", page.clone().into()),
            (
                &fragment,
                "format",
                Literal::new_simple_literal("text/markdown").into(),
            ),
            (
                &fragment,
                "body",
                Literal::new_simple_literal(body).into(),
            ),
            (&fragment, "order", Literal::from(order).into()),
            (
                &fragment,
                "inputRevision",
                self.revision.clone().into(),
            ),
            (
                &fragment,
                "contribution",
                self.contribution.clone().into(),
            ),
        ] {
            stream.write(fact(subject, field, object)).await?;
        }
        Ok(())
    }
}

fn fact(subject: &NamedNode, field: &str, object: Term) -> Quad {
    Quad::new(
        subject.clone(),
        if field == "type" {
            NamedNode::new_unchecked(RDF_TYPE)
        } else {
            term(field)
        },
        object,
        GraphName::DefaultGraph,
    )
}
