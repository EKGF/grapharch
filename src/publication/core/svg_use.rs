//! Validate bounded, local SVG geometry reuse.
use {
    anyhow::{Context, Result, ensure},
    roxmltree::Node,
    std::collections::BTreeMap,
};

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";

pub(in crate::publication) struct LocalUses<'a, 'input> {
    definitions:    BTreeMap<&'a str, Option<Node<'a, 'input>>>,
    expanded_bytes: usize,
}

impl<'a, 'input> LocalUses<'a, 'input> {
    pub(in crate::publication) fn new(root: Node<'a, 'input>) -> Self {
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

    pub(in crate::publication) fn validate_use(
        &mut self,
        element: Node<'a, 'input>,
    ) -> Result<()> {
        self.expand(element, &mut Vec::new())
    }

    fn expand(
        &mut self,
        element: Node<'a, 'input>,
        active: &mut Vec<&'a str>,
    ) -> Result<()> {
        let mut references = element.attributes().filter(|attr| {
            attr.name() == "href" &&
                matches!(attr.namespace(), None | Some(XLINK))
        });
        let id = references
            .next()
            .and_then(|attr| attr.value().strip_prefix('#'))
            .filter(|id| !id.is_empty())
            .context("SVG use requires a same-document reference")?;
        ensure!(
            references.next().is_none() &&
                element.first_child().is_none() &&
                element.has_tag_name((SVG, "use")),
            "SVG use must be an empty SVG element with one reference"
        );
        ensure!(
            active.len() < 16 && !active.contains(&id),
            "SVG use references are cyclic or exceed nesting budget"
        );
        let target = self
            .definitions
            .get(id)
            .copied()
            .flatten()
            .context("SVG use must reference a unique element")?;
        self.expanded_bytes += target.range().len();
        ensure!(
            self.expanded_bytes <= super::image_assets::MAX_IMAGE_BYTES,
            "SVG use expansion exceeds 8 MiB"
        );
        active.push(id);
        for node in target.descendants().filter(Node::is_element) {
            let tag = node.tag_name();
            ensure!(
                tag.namespace() == Some(SVG) &&
                    matches!(
                        tag.name(),
                        "symbol" |
                            "g" |
                            "path" |
                            "rect" |
                            "circle" |
                            "ellipse" |
                            "line" |
                            "polygon" |
                            "polyline" |
                            "use"
                    ),
                "SVG use must reference local vector geometry"
            );
            ensure!(
                node.attributes().all(|attr| {
                    if attr.name() == "href" {
                        return tag.name() == "use" &&
                            matches!(attr.namespace(), None | Some(XLINK));
                    }
                    attr.namespace().is_none() &&
                        !matches!(
                            attr.name(),
                            "style" |
                                "class" |
                                "filter" |
                                "mask" |
                                "clip-path" |
                                "marker" |
                                "marker-start" |
                                "marker-mid" |
                                "marker-end"
                        ) &&
                        !attr.value().to_ascii_lowercase().contains("url")
                }),
                "SVG reused geometry cannot reference paint servers or other \
                 resources"
            );
            if tag.name() == "use" {
                self.expand(node, active)?;
            }
        }
        active.pop();
        Ok(())
    }
}
