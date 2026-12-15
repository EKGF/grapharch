//! Status badge images, recorded as references without a retained asset.
//! Every Markdown image source (filesystem or pinned Git) classifies badges
//! here, so no source path can turn a badge into a fetch.
use {
    grapharch_core::namespace::{RDF_TYPE, term},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

/// An authored image destination that is a live status badge.
pub struct BadgeImage {
    url:         url::Url,
    destination: String,
}
impl BadgeImage {
    /// The badge `destination` names, or `None` for any other image.
    pub fn parse(destination: &str) -> Option<Self> {
        let url = url::Url::parse(destination).ok()?;
        grapharch_core::reference::is_badge(&url)
            .then(|| Self { url, destination: destination.to_owned() })
    }

    /// The reference quads linking `fragment` to the badge, never an asset.
    pub fn reference(&self, fragment: &NamedNode) -> Vec<Quad> {
        let reference =
            grapharch_core::dataset::identity("markdown-image-reference", &[
                fragment.as_str(),
                &self.destination,
            ]);
        let quad = |subject: &NamedNode, predicate: NamedNode, object: Term| {
            Quad::new(
                subject.clone(),
                predicate,
                object,
                GraphName::DefaultGraph,
            )
        };
        vec![
            quad(
                fragment,
                term("reference"),
                reference.clone().into(),
            ),
            quad(
                &reference,
                NamedNode::new_unchecked(RDF_TYPE),
                term("ExternalReference").into(),
            ),
            quad(
                &reference,
                term("referenceKind"),
                term("BadgeLink").into(),
            ),
            quad(
                &reference,
                term("url"),
                Literal::new_simple_literal(self.url.as_str()).into(),
            ),
            quad(
                &reference,
                NamedNode::new_unchecked("http://purl.org/dc/terms/identifier"),
                Literal::new_simple_literal(&self.destination).into(),
            ),
        ]
    }
}
