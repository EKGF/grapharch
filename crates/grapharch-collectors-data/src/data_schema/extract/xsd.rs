//! Named complex types and top-level elements of an XML Schema, with the
//! elements and attributes they declare.
use {
    super::super::model::Schema,
    anyhow::{Context, Result},
    roxmltree::Node,
};

const XS: &str = "http://www.w3.org/2001/XMLSchema";

fn is(node: &Node<'_, '_>, local: &str) -> bool {
    node.is_element() &&
        node.tag_name().name() == local &&
        node.tag_name().namespace() == Some(XS)
}

pub(crate) fn xsd(text: &str) -> Result<Schema> {
    let document = roxmltree::Document::parse(text)
        .context("XML Schema is not well-formed XML")?;
    let mut schema = Schema::default();
    for declaration in document.root_element().children() {
        if !(is(&declaration, "complexType") || is(&declaration, "element")) {
            continue;
        }
        let Some(name) = declaration.attribute("name") else {
            continue
        };
        let fields = declaration
            .descendants()
            .filter(|node| {
                *node != declaration &&
                    (is(node, "element") || is(node, "attribute"))
            })
            .filter_map(|node| {
                node.attribute("name")
                    .or_else(|| node.attribute("ref"))
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>();
        schema.push(name, fields)?;
    }
    Ok(schema)
}
