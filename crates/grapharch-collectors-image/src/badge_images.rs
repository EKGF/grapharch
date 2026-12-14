//! Status badge images, recorded as references without a retained asset.
use {
    grapharch_collector_support::source::FileInput,
    grapharch_core::namespace::term,
    oxrdf::{GraphName, Literal, NamedNode, Quad},
};

/// The reference quads of a badge image, or `None` for any other image.
pub fn reference(input: &FileInput, dest_url: &str) -> Option<Vec<Quad>> {
    let remote = url::Url::parse(dest_url).ok()?;
    if !grapharch_core::reference::is_badge(&remote) {
        return None;
    }
    let reference =
        grapharch_core::dataset::identity("markdown-image-reference", &[
            input.fragment_id().as_str(),
            dest_url,
        ]);
    Some(vec![
        input.quad(
            &input.fragment_id(),
            "reference",
            reference.clone(),
        ),
        input.quad(&reference, "type", term("ExternalReference")),
        input.quad(&reference, "referenceKind", term("BadgeLink")),
        input.quad(
            &reference,
            "url",
            Literal::new_simple_literal(remote.as_str()),
        ),
        Quad::new(
            reference,
            NamedNode::new_unchecked("http://purl.org/dc/terms/identifier"),
            Literal::new_simple_literal(dest_url),
            GraphName::DefaultGraph,
        ),
    ])
}
