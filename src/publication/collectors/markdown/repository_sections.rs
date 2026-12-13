//! Interpret conventional README headings and badges once, at collection.
//! Original sections remain in the owning contribution; renderers consume
//! roles.
use {
    crate::publication::{
        collectors::support::source::FileInput,
        core::{dataset::identity, repository::topic::Topic},
    },
    anyhow::Result,
    oxrdf::{Literal, Quad},
    pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd},
    std::ops::Range,
};

pub(in crate::publication::collectors) fn collect(
    input: &FileInput,
    body: &str,
    page: Option<&oxrdf::NamedNode>,
) -> Result<(String, Vec<Quad>)> {
    // bounded: offsets and retained text of one MAX_AUTHORED_BYTES source.
    let mut headings = Vec::new();
    let mut heading = None;
    let mut label = String::new();
    let mut badge_link = None;
    let mut badge = false;
    let mut badges = Vec::new();
    for (event, range) in Parser::new(body).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. })
                if level <= HeadingLevel::H2 =>
            {
                heading = Some((level, range.start));
                label.clear();
            },
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, start)) = heading.take() {
                    headings.push((level, start, label.clone()));
                }
            },
            Event::Text(text) | Event::Code(text) if heading.is_some() => {
                label.push_str(&text)
            },
            Event::Start(Tag::Link { .. }) => {
                badge_link = Some(range.start);
                badge = false;
            },
            Event::Start(Tag::Image { dest_url, .. }) => {
                if let Ok(url) = url::Url::parse(&dest_url) {
                    badge = matches!(
                        url.host_str(),
                        Some("img.shields.io" | "shields.io")
                    ) || url.path().ends_with("/badge.svg");
                }
            },
            Event::End(TagEnd::Link) => {
                if let Some(start) = badge_link.take() &&
                    badge
                {
                    badges.push(start..range.end);
                }
            },
            _ => {},
        }
    }
    let mut removed: Vec<Range<usize>> = Vec::new();
    let mut quads = Vec::new();
    let root = page.cloned().unwrap_or_else(|| input.fragment_id());
    for (index, (level, start, title)) in headings.iter().enumerate() {
        if *level != HeadingLevel::H2 {
            continue;
        }
        let Some(topic) = Topic::heading(title) else {
            continue
        };
        let end = headings
            .get(index + 1)
            .map_or(body.len(), |(_, start, _)| *start);
        let part = identity("repository-section", &[
            root.as_str(),
            topic.slug(),
            &start.to_string(),
        ]);
        quads.extend([
            input.quad(&root, "repositorySection", part.clone()),
            input.quad(
                &part,
                "type",
                crate::publication::core::namespace::term("ReadmeSection"),
            ),
            input.quad(
                &part,
                "repositoryTopic",
                crate::publication::core::namespace::term(topic.term()),
            ),
            input.quad(
                &part,
                "body",
                Literal::new_simple_literal(&body[*start..end]),
            ),
            input.quad(
                &part,
                "headingAnchor",
                Literal::new_simple_literal(
                    crate::publication::core::page::slug(title),
                ),
            ),
            input.quad(
                &part,
                "format",
                Literal::new_simple_literal("text/markdown"),
            ),
        ]);
        removed.push(*start..end);
    }
    for range in badges {
        quads.push(input.quad(
            &root,
            "repositoryBadge",
            Literal::new_simple_literal(&body[range.clone()]),
        ));
        removed.push(range);
    }
    removed.sort_by_key(|range| range.start);
    let mut cleaned = String::new();
    let mut cursor = 0;
    for range in removed {
        if range.start >= cursor {
            cleaned.push_str(&body[cursor..range.start]);
        }
        cursor = cursor.max(range.end);
    }
    cleaned.push_str(&body[cursor..]);
    Ok((cleaned, quads))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readme_roles_preserve_code_images_and_unrecognized_sections() {
        let input =
            FileInput::new("urn:p", "urn:readme", "README.md".into()).unwrap();
        let original = "# Project\n\n![Diagram](diagram.svg)\n\n```markdown\n#\
                        # License\n```\n\n## License\n\nOriginal legal \
                        text.\n\n### Third-party\n\nAn attribution.\n\n## \
                        Guides\n\nKeep these.\n";
        let (overview, quads) = collect(&input, original, None).unwrap();
        assert!(overview.contains("![Diagram](diagram.svg)"));
        assert!(overview.contains("```markdown\n## License\n```"));
        assert!(overview.contains("## Guides"));
        assert!(!overview.contains("Original legal text"));
        let retained = quads
            .iter()
            .find(|q| {
                q.predicate == crate::publication::core::namespace::term("body")
            })
            .unwrap();
        let oxrdf::Term::Literal(body) = &retained.object else {
            panic!("body must be literal")
        };
        assert!(body.value().contains("Original legal text"));
        assert!(body.value().contains("An attribution"));
        assert!(!body.value().contains("## Guides"));
    }
}
