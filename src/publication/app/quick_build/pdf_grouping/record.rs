//! The chosen grouping as RDF: one `ga:PdfGroup` per grouped PDF.
use {
    super::plan::{Candidate, PdfGroup},
    crate::publication::core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

impl PdfGroup {
    /// The statements recording the group, for the website `site`.
    pub(in crate::publication::app::quick_build) fn quads(
        &self,
        site: &str,
        candidates: &[Candidate],
    ) -> Vec<Quad> {
        let node = identity("pdf-group", &[site, self.slug.as_str()]);
        let quad = |predicate: NamedNode, object: Term| {
            Quad::new(
                node.clone(),
                predicate,
                object,
                GraphName::DefaultGraph,
            )
        };
        let mut quads = vec![
            quad(
                NamedNode::new_unchecked(RDF_TYPE),
                term("PdfGroup").into(),
            ),
            quad(term("pdfGroupLevel"), self.level.node().into()),
            quad(
                term("route"),
                Literal::new_simple_literal(self.route().as_str()).into(),
            ),
            quad(
                term("estimatedTermCount"),
                Literal::from(self.terms as u64).into(),
            ),
            quad(term("pdfGroupOf"), self.node.clone().into()),
        ];
        // bounded: the group's members.
        for &index in &self.members {
            quads.push(quad(
                term("pdfGroupMember"),
                candidates[index].ontology.clone().into(),
            ));
        }
        quads
    }
}
