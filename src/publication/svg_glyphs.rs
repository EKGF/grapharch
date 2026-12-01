//! Validate SVG glyph reuse without allowing external loads or recursive
//! expansion.
use {
    anyhow::{Context, Result, ensure},
    roxmltree::Node,
    std::collections::BTreeMap,
};

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";

pub(super) struct Glyphs<'a, 'input> {
    definitions:    BTreeMap<&'a str, Option<Node<'a, 'input>>>,
    expanded_bytes: usize,
}

impl<'a, 'input> Glyphs<'a, 'input> {
    pub(super) fn new(root: Node<'a, 'input>) -> Self {
        let mut definitions = BTreeMap::new(); // bounded: XML parser node budget.
        for node in root.descendants().filter(Node::is_element) {
            if let Some(id) = node.attribute("id") {
                definitions
                    .entry(id)
                    .and_modify(|value| *value = None)
                    .or_insert(Some(node));
            }
        }
        Self { definitions, expanded_bytes: 0 }
    }

    pub(super) fn validate_use(
        &mut self,
        element: Node<'a, 'input>,
    ) -> Result<()> {
        let mut references = element.attributes().filter(|attr| {
            attr.name() == "href" &&
                matches!(attr.namespace(), None | Some(XLINK))
        });
        let id = references
            .next()
            .and_then(|attr| attr.value().strip_prefix('#'))
            .filter(|id| !id.is_empty())
            .context("SVG glyph use must reference a local symbol")?;
        ensure!(
            references.next().is_none() &&
                element.first_child().is_none() &&
                element.has_tag_name((SVG, "use")),
            "SVG glyph use must be an empty SVG element with one reference"
        );
        let symbol = self
            .definitions
            .get(id)
            .copied()
            .flatten()
            .context("SVG glyph use must reference a unique symbol")?;
        let mut paths = symbol.children().filter(Node::is_element);
        let path = paths
            .next()
            .context("SVG glyph symbol is missing its path")?;
        ensure!(
            symbol.has_tag_name((SVG, "symbol")) &&
                symbol.attributes().all(|attr| {
                    attr.namespace().is_none() &&
                        matches!(attr.name(), "id" | "overflow")
                }) &&
                symbol.parent_element().is_some_and(|defs| {
                    defs.has_tag_name((SVG, "defs")) &&
                        defs.parent_element() ==
                            Some(element.document().root_element())
                }) &&
                paths.next().is_none() &&
                path.has_tag_name((SVG, "path")) &&
                path.first_child().is_none() &&
                path.attributes().all(|attr| {
                    attr.namespace().is_none() &&
                        matches!(attr.name(), "d" | "fill" | "fill-rule") &&
                        !attr.value().to_ascii_lowercase().contains("url")
                }),
            "SVG glyph use must reference a non-recursive path symbol in root \
             definitions"
        );
        self.expanded_bytes += symbol.range().len();
        ensure!(
            self.expanded_bytes <= super::image_assets::MAX_IMAGE_BYTES,
            "SVG glyph expansion exceeds 8 MiB"
        );
        Ok(())
    }
}
