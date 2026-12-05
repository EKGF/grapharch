//! Route and namespace a retained engine SVG without performing layout.
use {
    super::{Projection, plantuml_source},
    anyhow::Result,
    sha2::{Digest, Sha256},
};
pub(crate) fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
/// A resolved page link in the form diagrams accept: a path relative to the
/// page, such as one from the site's root page (`data/x/#a`), is spelled
/// `./data/x/#a`; fragments, dot-relative paths and absolute URLs stay.
pub(crate) fn page_relative(value: String) -> String {
    let scheme = value
        .split_once(':')
        .is_some_and(|(scheme, _)| !scheme.contains(['/', '#', '?']));
    if value.is_empty() ||
        scheme ||
        value.starts_with(['#', '/']) ||
        value.starts_with("./") ||
        value.starts_with("../")
    {
        value
    } else {
        format!("./{value}")
    }
}

pub(crate) fn safe_link(value: &str) -> Result<()> {
    anyhow::ensure!(
        !value.chars().any(char::is_control) && !value.contains('\\'),
        "invalid diagram link"
    );
    anyhow::ensure!(
        value.starts_with('#') ||
            value.starts_with("./") ||
            value.starts_with("../") ||
            value.starts_with("https://") ||
            value.starts_with("http://"),
        "unsupported class diagram link {value}"
    );
    Ok(())
}

/// Opaque node identities shared by the publication adapter and its theme.
pub(crate) fn nodes(
    diagram: &super::Diagram,
) -> std::collections::BTreeMap<String, &super::Node> {
    plantuml_source::PlantUmlSource::index(diagram)
        .into_values()
        .enumerate()
        .map(|(index, node)| (format!("n{index}"), node))
        .collect() // bounded: retained diagram node budget.
}

pub(crate) fn draw(projection: &Projection, links: bool) -> Result<String> {
    let mut result = projection.svg.clone();
    for (index, node) in
        plantuml_source::PlantUmlSource::index(&projection.diagram)
            .values()
            .enumerate()
    {
        let placeholder = format!("./grapharch-node/n{index}");
        for name in ["xlink:title", "title"] {
            let replacement = if links {
                format!("{name}=\"{}\"", xml(&node.id))
            } else {
                String::new()
            };
            result = result
                .replace(&format!("{name}=\"{placeholder}\""), &replacement);
        }
        for name in ["xlink:href", "href"] {
            let original = format!("{name}=\"{placeholder}\"");
            let replacement = if links {
                match &node.link {
                    Some(link) => {
                        safe_link(link)?;
                        format!(
                            "{name}=\"{}\" title=\"{}\" \
                             data-grapharch-node=\"n{index}\"",
                            xml(link),
                            xml(&node.id)
                        )
                    },
                    None => {
                        format!(
                            "title=\"{}\" data-grapharch-node=\"n{index}\"",
                            xml(&node.id)
                        )
                    },
                }
            } else {
                format!("data-grapharch-node=\"n{index}\"")
            };
            result = result.replace(&original, &replacement);
        }
    }
    let namespace = format!(
        "owl-{}-",
        hex::encode(Sha256::digest(serde_json::to_vec(
            &projection.diagram
        )?))
    );
    let document = roxmltree::Document::parse(&result)?;
    let ids: Vec<String> = document
        .descendants()
        .filter_map(|node| node.attribute("id").map(str::to_owned))
        .collect(); // bounded: validated 256 KiB SVG.
    let responsive = if links {
        let width: f64 = document
            .root_element()
            .attribute("viewBox")
            .and_then(|value| value.split_whitespace().nth(2))
            .ok_or_else(|| {
                anyhow::anyhow!("class diagram has no viewBox width")
            })?
            .parse()?;
        anyhow::ensure!(
            width.is_finite() && width > 0.0,
            "invalid class diagram width"
        );
        format!("display:block;width:{width}px;max-width:none;height:auto")
    } else {
        String::from("display:block;max-width:100%;height:auto")
    };
    let style = document
        .root_element()
        .attribute("style")
        .map(str::to_owned);
    let references: Vec<_> = ["aria-labelledby", "aria-describedby"]
        .into_iter()
        .filter_map(|attribute| {
            document
                .root_element()
                .attribute(attribute)
                .map(|value| (attribute, value.to_owned()))
        })
        .collect(); // bounded: two root accessibility attributes.
    for (attribute, value) in references {
        let names = value
            .split_whitespace()
            .map(|id| format!("{namespace}{id}"))
            .collect::<Vec<_>>()
            .join(" "); // bounded: root SVG accessibility references.
        result = result.replace(
            &format!("{attribute}=\"{value}\""),
            &format!("{attribute}=\"{names}\""),
        );
    }
    for id in ids {
        result = result
            .replace(
                &format!("id=\"{id}\""),
                &format!("id=\"{namespace}{id}\""),
            )
            .replace(
                &format!("url(#{id})"),
                &format!("url(#{namespace}{id})"),
            );
    }
    if let Some(style) = style {
        result = result.replacen(
            &format!("style=\"{style}\""),
            &format!("style=\"{responsive}\""),
            1,
        );
    } else {
        result = result.replacen(
            "<svg ",
            &format!("<svg style=\"{responsive}\" "),
            1,
        );
    }
    Ok(result)
}

/// The retained plain-language description of the drawn UML elements.
pub(crate) fn description(projection: &Projection) -> Result<String> {
    Ok(projection.description.clone())
}

#[cfg(test)]
mod tests {
    use super::{page_relative, safe_link};

    #[test]
    fn links_from_the_root_page_are_accepted_as_dot_relative() {
        let link = page_relative("data/ontologies/part002/#prop-286".into());
        assert_eq!(link, "./data/ontologies/part002/#prop-286");
        safe_link(&link).unwrap();
        for kept in ["#a", "./a/", "../a/#b", "https://example.org/x#y"] {
            assert_eq!(page_relative(kept.into()), kept);
        }
    }
}
