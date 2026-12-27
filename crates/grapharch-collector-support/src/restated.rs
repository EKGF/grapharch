//! One contribution, written again from the graph without the resources that
//! are no GraphArch resources after all. The source itself is not read again:
//! a file, a document at a URL and one in a Git repository are the same here.
use {
    crate::unusable_resources::UnusableResources,
    anyhow::{Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        SourceRole,
        dataset::{CONTROL, Dataset, stated_graph},
        diagnostic_graph::Observer,
        namespace::{AT_LOCATION, is_made_up, term},
        writer::ContributionStream,
    },
    oxrdf::{Literal, NamedNode, NamedOrBlankNode, Quad, Term},
};

/// The current contribution of one source, without `unusable`.
pub struct RestatedContribution {
    dataset:   Dataset,
    project:   NamedNode,
    processor: NamedNode,
    source:    String,
    unusable:  UnusableResources,
    /// The contributions of the processor before this one replaces its own.
    snapshot:  NamedNode,
}

impl RestatedContribution {
    /// Pin what `processor` contributes now.
    pub async fn new(
        dataset: &Dataset,
        project: &NamedNode,
        processor: NamedNode,
        source: String,
        unusable: UnusableResources,
    ) -> Result<Self> {
        let snapshot = dataset
            .snapshot_for_processor(project.as_str(), processor.as_str())
            .await?;
        Ok(Self {
            dataset: dataset.clone(),
            project: project.clone(),
            processor,
            source,
            unusable,
            snapshot,
        })
    }

    fn query(&self) -> String {
        format!(
            "SELECT ?subject ?predicate ?object ?graph ?revision WHERE {{ {} \
             GRAPH <{CONTROL}> {{ ?_attempt0 {} {} ; {} ?revision . \
             ?_physical0 {} ?graph }} }}",
            Dataset::contribution_pattern(
                &self.snapshot,
                "?subject ?predicate ?object",
                0
            ),
            term("source"),
            Literal::new_simple_literal(&self.source),
            term("revision"),
            term("original"),
        )
    }
}

#[async_trait]
impl Collector for RestatedContribution {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    &self.source,
            describes: Described::Restated,
        })
    }

    /// The statements are already in the graph, so failing to read them is a
    /// failure of the graph.
    fn role(&self) -> SourceRole { SourceRole::Definition }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let mut rows = self.dataset.select(self.query()).await?;
        let mut revision = None;
        // Where the source is, when its identity does not say so.
        let mut file = None;
        while let Some(row) = rows.next().await? {
            let (Term::Literal(graph), Term::Literal(stated)) =
                (&row["graph"], &row["revision"])
            else {
                anyhow::bail!("a contribution without a graph or revision")
            };
            if revision.is_none() {
                revision = Some(stated.value().to_owned());
            }
            let Term::NamedNode(predicate) = &row["predicate"] else {
                anyhow::bail!("a predicate must be an IRI")
            };
            let quad = Quad::new(
                match &row["subject"] {
                    Term::NamedNode(node) => {
                        NamedOrBlankNode::from(node.clone())
                    },
                    Term::BlankNode(node) => node.clone().into(),
                    other => anyhow::bail!("{other} cannot be a subject"),
                },
                predicate.clone(),
                row["object"].clone(),
                stated_graph(graph)?,
            );
            if quad.predicate.as_str() == AT_LOCATION &&
                let (
                    NamedOrBlankNode::NamedNode(subject),
                    Term::NamedNode(location),
                ) = (&quad.subject, &quad.object) &&
                subject.as_str() == self.source &&
                is_made_up(&self.source)
            {
                file = Some(location.as_str().to_owned());
            }
            if !self.unusable.contains(&quad) {
                output.write(quad).await?;
            }
        }
        ensure!(
            revision.is_some(),
            "{} has no contribution to write again",
            self.source
        );
        self.unusable
            .report(
                &Observer {
                    project:   self.project.as_str(),
                    processor: self.processor.as_str(),
                    source:    &self.source,
                },
                file.as_deref().unwrap_or(&self.source),
                output,
            )
            .await?;
        Ok(self.unusable.revision(revision.unwrap_or_default()))
    }
}
