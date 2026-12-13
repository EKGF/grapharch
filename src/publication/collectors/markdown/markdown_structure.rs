//! Identify logical sections and examples in one Markdown document.
use {
    crate::publication::{
        collectors::support::source::FileInput,
        core::{
            dataset::identity,
            markdown::heading_ids::{HeadingIds, HeadingRule},
            namespace::term,
        },
    },
    anyhow::{Result, ensure},
    oxrdf::{Literal, NamedNode, Quad},
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    std::collections::{BTreeMap, HashSet},
};

pub(in crate::publication::collectors) fn fragment_hints(
    hints: &BTreeMap<String, String>,
    whole: &NamedNode,
) -> Result<BTreeMap<String, NamedNode>> {
    ensure!(
        hints.len() <= 1024,
        "Markdown exceeds 1024 fragment hints"
    );
    let mut fragments = BTreeMap::new(); // bounded: at most 1024 source hints.
    let mut seen = HashSet::new(); // bounded: at most 1024 source hints.
    for (anchor, iri) in hints {
        let fragment = NamedNode::new(iri)?;
        ensure!(
            &fragment != whole,
            "section fragment must be distinct from the whole fragment"
        );
        ensure!(
            seen.insert(fragment.clone()),
            "duplicate Markdown fragment IRI {fragment}"
        );
        fragments.insert(anchor.clone(), fragment);
    }
    Ok(fragments)
}

pub(in crate::publication::collectors) fn describe(
    input: &FileInput,
    page: &NamedNode,
    body: &str,
    fragments: &BTreeMap<String, NamedNode>,
    heading_rule: HeadingRule,
) -> Result<Vec<Quad>> {
    let events: Vec<_> = Parser::new_ext(
        body,
        crate::publication::core::markdown::options(),
    )
    .into_offset_iter()
    .collect();
    let mut sections = vec![(
        0usize,
        "Introduction".to_owned(),
        0usize,
        String::from("introduction"),
    )];
    let mut slugs = HeadingIds::default();
    for (index, (event, range)) in events.iter().enumerate() {
        if let Event::Start(Tag::Heading { level, .. }) = event {
            let mut title = String::new();
            for (event, _) in &events[index + 1..] {
                match event {
                    Event::End(TagEnd::Heading(_)) => break,
                    Event::Text(text) | Event::Code(text) => {
                        title.push_str(text)
                    },
                    _ => {},
                }
            }
            let slug = slugs.next(&title, heading_rule);
            let start = if body[..range.start].trim().is_empty() {
                sections.clear();
                0
            } else {
                range.start
            };
            sections.push((start, title, *level as usize, slug));
        }
    }
    ensure!(
        sections.len() <= 1024,
        "Markdown document exceeds 1024-topic budget"
    );
    for anchor in fragments.keys() {
        ensure!(
            sections.iter().any(|section| &section.3 == anchor),
            "missing Markdown section anchor {anchor}"
        );
    }
    let boundaries =
        crate::publication::core::content_blocks::Fragments::read(body)?;
    // bounded: all retained section bodies and wrappers share a 4 MiB source
    // budget.
    let mut output = Vec::new();
    let mut content_bytes = 0usize;
    let mut parents: Vec<(usize, NamedNode)> = Vec::new();
    for (index, (start, title, level, slug)) in sections.iter().enumerate() {
        let end = sections
            .get(index + 1)
            .map_or(body.len(), |section| section.0);
        let topic = identity("topic", &[
            page.as_str(),
            if *level == 0 { "preamble" } else { "heading" },
            slug,
        ]);
        let fragment = fragments
            .get(slug)
            .cloned()
            .unwrap_or_else(|| identity("topic-fragment", &[topic.as_str()]));
        let completed = crate::publication::core::footnotes::complete(
            &body[*start..end],
            body,
        )?;
        let text = completed.as_str();
        let (prefix, suffix) = boundaries.context(*start, end)?;
        content_bytes += text.len() + prefix.len() + suffix.len();
        ensure!(
            content_bytes <= 4 * 1024 * 1024,
            "Markdown exceeds 4 MiB aggregate section content budget"
        );
        for (predicate, context) in
            [("contentPrefix", prefix), ("contentSuffix", suffix)]
        {
            if !context.is_empty() {
                output.push(input.quad(
                    &fragment,
                    predicate,
                    Literal::new_simple_literal(context),
                ));
            }
        }
        output.extend([
            input.quad(page, "topic", topic.clone()),
            input.quad(&topic, "type", term("Topic")),
            input.quad(&topic, "type", term("Component")),
            input.quad(&topic, "partOf", page.clone()),
            input.quad(&topic, "fragment", fragment.clone()),
            input.quad(
                &topic,
                "headingAnchor",
                Literal::new_simple_literal(slug),
            ),
            input.quad(&fragment, "type", term("Fragment")),
            input.quad(&fragment, "subject", topic.clone()),
            input.quad(&fragment, "partOf", page.clone()),
            input.quad(
                &fragment,
                "body",
                Literal::new_simple_literal(text),
            ),
            input.quad(
                &fragment,
                "format",
                Literal::new_simple_literal("text/markdown"),
            ),
            input.quad(&fragment, "order", Literal::from(index as u32)),
            input.quad(&fragment, "derivedFrom", input.fragment_id()),
            input.quad(
                &fragment,
                "contribution",
                identity("contribution", &[
                    input.project.as_str(),
                    input.collector.as_str(),
                    input.source()?,
                ]),
            ),
        ]);
        output.push(Quad::new(
            topic.clone(),
            NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
            Literal::new_simple_literal(title),
            oxrdf::GraphName::DefaultGraph,
        ));
        while parents.last().is_some_and(|parent| parent.0 >= *level) {
            parents.pop();
        }
        if let Some((_, parent)) = parents.last() {
            output.push(input.quad(&topic, "parentTopic", parent.clone()));
        }
        parents.push((*level, topic.clone()));
        let mut example_index = 0;
        let mut code = None;
        for event in Parser::new_ext(
            text,
            crate::publication::core::markdown::options(),
        ) {
            match event {
                Event::Start(Tag::CodeBlock(kind)) => {
                    let language = match kind {
                        pulldown_cmark::CodeBlockKind::Fenced(language) => {
                            language.into_string()
                        },
                        _ => String::new(),
                    };
                    if language !=
                        crate::publication::core::content_blocks::LANGUAGE
                    {
                        code = Some((language, String::new()));
                    }
                },
                Event::Text(text) if code.is_some() => {
                    code.as_mut().unwrap().1.push_str(&text)
                },
                Event::End(TagEnd::CodeBlock) => {
                    if let Some((language, body)) = code.take() {
                        let example = identity("code-example", &[
                            topic.as_str(),
                            &example_index.to_string(),
                        ]);
                        let example_fragment =
                            identity("example-fragment", &[example.as_str()]);
                        example_index += 1;
                        output.extend([
                            input.quad(&topic, "example", example.clone()),
                            input.quad(&example, "type", term("Example")),
                            input.quad(&example, "partOf", topic.clone()),
                            input.quad(
                                &example,
                                "fragment",
                                example_fragment.clone(),
                            ),
                            input.quad(
                                &example_fragment,
                                "type",
                                term("Fragment"),
                            ),
                            input.quad(
                                &example_fragment,
                                "subject",
                                example.clone(),
                            ),
                            input.quad(
                                &example_fragment,
                                "body",
                                Literal::new_simple_literal(body),
                            ),
                            input.quad(
                                &example_fragment,
                                "format",
                                Literal::new_simple_literal("text/plain"),
                            ),
                            input.quad(
                                &example_fragment,
                                "derivedFrom",
                                input.fragment_id(),
                            ),
                            input.quad(
                                &example_fragment,
                                "contribution",
                                identity("contribution", &[
                                    input.project.as_str(),
                                    input.collector.as_str(),
                                    input.source()?,
                                ]),
                            ),
                            input.quad(
                                &example,
                                "language",
                                Literal::new_simple_literal(language),
                            ),
                            input.quad(
                                &example,
                                "derivedFrom",
                                input.fragment_id(),
                            ),
                        ]);
                    }
                },
                _ => {},
            }
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_note_bodies_cannot_amplify_section_storage_without_bound()
    -> Result<()> {
        let input = FileInput::new("urn:p", "urn:c", "notes.md".into())?;
        let page = NamedNode::new("urn:page")?;
        let mut body = String::new();
        for number in 0..80 {
            body.push_str(&format!(
                "# Section {number}\n\nEvidence[^shared].\n\n"
            ));
        }
        body.push_str("[^shared]: ");
        body.push_str(&"e".repeat(60 * 1024));
        body.push('\n');
        let result = describe(
            &input,
            &page,
            &body,
            &BTreeMap::new(),
            HeadingRule::Github,
        );
        assert!(
            result.is_err(),
            "repeated definitions must obey the aggregate source budget"
        );
        let error = result.err().unwrap();
        assert!(error.to_string().contains("section content budget"));
        Ok(())
    }
}
