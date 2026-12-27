//! The plan of the outputs as RDF.
use {
    super::{
        plan::OutputPlan,
        planned::{OutputOrigin, PlannedOutput},
    },
    anyhow::Result,
    grapharch_core::{
        dataset::Stage,
        namespace::{RDF_TYPE, term},
        output::{OUTPUT_PLANNER, OutputIri, OutputKind},
        pdf_name::Edition,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

const REVISION: &str = "output-plan-v1";

impl OutputPlan {
    /// Record the plan beside the publication plans of `project`. It is no
    /// part of the revision those are made from, so no page shows it.
    pub async fn record(
        &self,
        project: &NamedNode,
        writer: &GraphWriter,
    ) -> Result<()> {
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                OUTPUT_PLANNER,
                project.as_str(),
                REVISION,
                Stage::Plan,
            )
            .await?;
        for (iri, output) in self.outputs() {
            for quad in output.quads(project, iri, self.edition()) {
                stream.write(quad).await?;
            }
        }
        stream.complete().await
    }
}

impl PlannedOutput {
    // bounded: at most nine statements, and one per further address.
    fn quads(
        &self,
        project: &NamedNode,
        iri: &OutputIri,
        edition: &Edition,
    ) -> Vec<Quad> {
        let node = iri.as_named_node();
        let mut statements: Vec<(NamedNode, Term)> = vec![
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term("Output").into(),
            ),
            (term("outputKind"), self.kind.iri().into()),
            (
                term("outputPath"),
                Literal::new_simple_literal(self.published.as_str()).into(),
            ),
        ];
        statements.extend(self.further.iter().map(|address| {
            (
                term("furtherPath"),
                Literal::new_simple_literal(address.as_str()).into(),
            )
        }));
        if let Some(subject) = &self.subject {
            statements.push((term("outputSubject"), subject.clone().into()));
        }
        // The default edition has no name, so it is not stated.
        if let Edition::Named(name) = self.edition.as_ref().unwrap_or(edition) {
            statements.push((
                term("edition"),
                Literal::new_simple_literal(name.as_str()).into(),
            ));
        }
        match &self.origin {
            OutputOrigin::Declared { target } => {
                statements.push((term("outputTarget"), target.clone().into()));
            },
            OutputOrigin::Inferred { evidence } => {
                statements.extend([
                    (term("outputKind"), OutputKind::inferred().into()),
                    (term("outputEvidence"), evidence.clone().into()),
                ]);
            },
        }
        std::iter::once(Quad::new(
            project.clone(),
            term("plannedOutput"),
            node.clone(),
            GraphName::DefaultGraph,
        ))
        .chain(statements.into_iter().map(|(predicate, object)| {
            Quad::new(
                node.clone(),
                predicate,
                object,
                GraphName::DefaultGraph,
            )
        }))
        .collect()
    }
}
