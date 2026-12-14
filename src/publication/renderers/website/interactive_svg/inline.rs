//! Inline markup for a projected SVG: the root element only, with every
//! document-local ID namespaced so several diagrams can share one page.
use {
    crate::publication::renderers::engine::markup::html_escape,
    anyhow::{Result, ensure},
    std::ops::Range,
};

/// A projected SVG ready to embed directly in a page.
#[derive(Clone)]
pub(in crate::publication::renderers::website) struct InlineSvg {
    /// The root `<svg>` element without its fixed size or ARIA attributes.
    markup:                                               String,
    /// The natural width, in CSS pixels, from the viewport.
    pub(in crate::publication::renderers::website) width: f64,
}

impl InlineSvg {
    /// `None` when the SVG carries a stylesheet: its rules would apply to the
    /// whole page, so it stays an isolated `<object>` document.
    pub(super) fn try_new(
        source: &str,
        prefix: &str,
        width: f64,
    ) -> Result<Option<Self>> {
        let document = roxmltree::Document::parse(source)?;
        if document
            .descendants()
            .any(|node| node.is_element() && node.tag_name().name() == "style")
        {
            return Ok(None);
        }
        let root = document.root_element();
        let mut edits: Vec<(Range<usize>, String)> = Vec::new(); // bounded: validated SVG elements.
        for node in document.descendants().filter(|node| node.is_element()) {
            let is_root = node == root;
            for attribute in node.attributes() {
                let name = attribute.name();
                let value = attribute.value();
                if is_root &&
                    matches!(name, "width" | "height" | "style" | "role") ||
                    is_root && name.starts_with("aria-")
                {
                    edits.push((attribute.range(), String::new()));
                } else if name == "id" {
                    edits.push((
                        attribute.range_value(),
                        format!("{prefix}{value}"),
                    ));
                } else if name == "href" && value.starts_with('#') {
                    edits.push((
                        attribute.range_value(),
                        format!("#{prefix}{}", &value[1..]),
                    ));
                } else if value.contains("url(#") {
                    edits.push((
                        attribute.range_value(),
                        value.replace("url(#", &format!("url(#{prefix}")),
                    ));
                }
            }
        }
        edits.sort_by_key(|(range, _)| range.start);
        let range = root.range();
        let mut markup = String::with_capacity(range.len());
        let mut offset = range.start;
        for (edit, value) in edits {
            ensure!(
                edit.start >= offset,
                "overlapping inline SVG edits"
            );
            markup.push_str(&source[offset..edit.start]);
            markup.push_str(&html_escape(&value));
            offset = edit.end;
        }
        markup.push_str(&source[offset..range.end]);
        ensure!(
            markup.starts_with("<svg"),
            "inline SVG must start with its root"
        );
        Ok(Some(Self { markup, width }))
    }

    /// The root element with an accessible name and page-relative links.
    pub(in crate::publication::renderers::website) fn html(
        &self,
        label: &str,
        page_prefix: &str,
    ) -> Result<String> {
        let mut html = format!(
            "<svg role=\"img\" aria-label=\"{}\" width=\"100%\"",
            html_escape(label)
        );
        let document = roxmltree::Document::parse(&self.markup)?;
        let mut offset = 4;
        for anchor in document.descendants().filter(roxmltree::Node::is_element)
        {
            if anchor.tag_name().name() != "a" {
                continue;
            }
            for attribute in
                anchor.attributes().filter(|attr| attr.name() == "href")
            {
                // Projection resolved document links from the assets directory.
                // Rebase that single parent step onto the page containing this
                // SVG.
                if let Some(target) = attribute.value().strip_prefix("../") {
                    let range = attribute.range_value();
                    html.push_str(&self.markup[offset..range.start]);
                    if page_prefix.is_empty() && target.is_empty() {
                        html.push_str("./");
                    } else {
                        html.push_str(page_prefix);
                        html.push_str(&html_escape(target));
                    }
                    offset = range.end;
                }
            }
        }
        html.push_str(&self.markup[offset..]);
        Ok(html)
    }
}

#[cfg(test)]
mod tests {
    use super::InlineSvg;

    #[test]
    fn ids_are_namespaced_and_stylesheets_stay_isolated() {
        let source = r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="80px" height="40px" style="width:80px" viewBox="0 0 80 40"><defs><linearGradient id="g"/></defs><g id="a"><rect fill="url(#g)"/><a xlink:href="#a" href="/x/"><text>X</text></a></g></svg>"##;
        let inline = InlineSvg::try_new(source, "p1-", 80.0).unwrap().unwrap();
        let html = inline.html("A \"diagram\"", "../../").unwrap();
        assert!(
            html.starts_with(
                "<svg role=\"img\" aria-label=\"A &quot;diagram&quot;\""
            ),
            "{html}"
        );
        assert!(html.contains("id=\"p1-g\"") && html.contains("id=\"p1-a\""));
        assert!(
            html.contains("url(#p1-g)") &&
                html.contains("xlink:href=\"#p1-a\"")
        );
        assert!(html.contains("href=\"/x/\""));
        assert!(!html.contains("80px") && !html.contains("<?xml"));
        let styled = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><style>rect{fill:red}</style></svg>"#;
        assert!(InlineSvg::try_new(styled, "p-", 1.0).unwrap().is_none());
    }
}
