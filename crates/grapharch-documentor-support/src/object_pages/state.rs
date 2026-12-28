//! The states that things are in, as badges beside their titles.
use {
    super::rail::{LABEL, count},
    anyhow::Result,
    grapharch_core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

/// A state, whose badge all things in that state share.
pub struct ThingState<'a> {
    /// The IRI of the state.
    pub iri:   &'a NamedNode,
    /// The name of the state.
    pub title: String,
    /// The name of the phase it is in, and the position of that phase among
    /// the phases of the lifecycle.
    pub phase: Option<(String, usize)>,
}

impl ThingState<'_> {
    /// The badge of the state `iri`.
    pub(super) fn badge(project: &str, iri: &NamedNode) -> NamedNode {
        identity("thing-state", &[project, iri.as_str()])
    }

    /// State the badge once for the website.
    pub async fn write(
        &self,
        stream: &mut ContributionStream,
        project: &str,
    ) -> Result<()> {
        let iri = Self::badge(project, self.iri);
        let text = |text: &str| Term::from(Literal::new_simple_literal(text));
        let mut stated: Vec<(NamedNode, Term)> = vec![
            // bounded: four facts.
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term("ThingState").into(),
            ),
            (NamedNode::new_unchecked(LABEL), text(&self.title)),
        ];
        if let Some((phase, position)) = &self.phase {
            stated.push((term("statePhase"), text(phase)));
            stated.push((term("statePhaseOrder"), count(*position)));
        }
        for (predicate, object) in stated {
            stream
                .write(Quad::new(
                    iri.clone(),
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        Ok(())
    }
}
