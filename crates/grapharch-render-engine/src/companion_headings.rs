//! Heading levels of a website page in its companion PDF. A page is split
//! into one fragment per heading; each keeps its nesting depth in the page's
//! topic tree rather than restarting at the top level, and a leading level-one
//! heading that repeats the page title gives way to the chapter heading the
//! page's placement already writes.
use {
    super::{content::Entry, markup::Markdown, model::Plan},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    pulldown_cmark::{Event, HeadingLevel, Tag, TagEnd},
};

/// Deepest topic tree a page may nest.
const MAX_TOPIC_DEPTH: usize = 6;

/// The heading state of the placement being written.
#[derive(Default)]
pub struct CompanionHeadings {
    /// The placement whose title heading was replaced by its chapter heading.
    retitled: Option<NamedNode>,
}

impl CompanionHeadings {
    /// Adjust one entry's Markdown before it is written; returns the anchors
    /// of a removed title heading, which the chapter heading then carries.
    pub async fn apply(
        &mut self,
        plan: &Plan,
        entry: &Entry,
        markdown: &mut Markdown<'_>,
    ) -> Result<Vec<String>> {
        if entry.first {
            self.retitled = None;
        }
        if let Some(depth) = topic_depth(plan, &entry.fragment).await? {
            markdown.set_heading_depth(depth);
        }
        let mut anchors = Vec::new(); // bounded: one heading.
        if entry.first &&
            let Some((names, end)) =
                title_heading(&markdown.events, &entry.title)
        {
            markdown.events.drain(..=end);
            self.retitled = Some(entry.placement.clone());
            anchors = names;
        }
        if self.retitled.as_ref() == Some(&entry.placement) {
            // The removed title occupied the chapter's own level.
            markdown.component_depth -= 1;
        }
        Ok(anchors)
    }
}

/// The depth of a fragment's topic in its page's topic tree, from one.
async fn topic_depth(
    plan: &Plan,
    fragment: &NamedNode,
) -> Result<Option<usize>> {
    let Some(Term::NamedNode(mut topic)) =
        plan.source.optional(fragment, "subject").await?
    else {
        return Ok(None);
    };
    if !plan.source.has_type(&topic, "Topic").await? {
        return Ok(None);
    }
    let mut depth = 1;
    while let Some(parent) = plan.source.optional(&topic, "parentTopic").await?
    {
        let Term::NamedNode(parent) = parent else {
            bail!("parentTopic of {topic} must be an IRI")
        };
        depth += 1;
        ensure!(
            depth <= MAX_TOPIC_DEPTH,
            "topic tree of {fragment} exceeds {MAX_TOPIC_DEPTH} levels"
        );
        topic = parent;
    }
    Ok(Some(depth))
}

/// A leading level-one heading whose text is the page title: its anchors,
/// with the names that its author gave, and the index of its end event.
fn title_heading(
    events: &[Event<'_>],
    title: &str,
) -> Option<(Vec<String>, usize)> {
    let Some(Event::Start(Tag::Heading {
        level: HeadingLevel::H1, id, ..
    })) = events.first()
    else {
        return None;
    };
    let end = events
        .iter()
        .position(|event| matches!(event, Event::End(TagEnd::Heading(_))))?;
    let text: String = events[1..end]
        .iter()
        .filter_map(|event| {
            match event {
                Event::Text(text) | Event::Code(text) => Some(text.as_ref()),
                _ => None,
            }
        })
        .collect();
    if text.trim() != title.trim() {
        return None;
    }
    let named = events[1..end].iter().filter_map(|event| {
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => {
                grapharch_core::anchor::label(dest_url)
            },
            _ => None,
        }
    });
    let anchors = id.iter().map(AsRef::as_ref).chain(named);
    Some((anchors.map(str::to_owned).collect(), end))
}

#[cfg(test)]
mod tests {
    use {super::title_heading, pulldown_cmark::Parser};

    #[test]
    fn only_a_leading_level_one_heading_with_the_page_title_is_the_title() {
        let events = |source| Parser::new(source).collect::<Vec<_>>();
        assert_eq!(
            title_heading(&events("# Guide\n\nText.\n"), "Guide"),
            Some((Vec::new(), 2))
        );
        assert_eq!(
            title_heading(
                &events("# Guide[](urn:grapharch:anchor:top)\n"),
                "Guide"
            ),
            Some((vec!["top".to_owned()], 4))
        );
        assert_eq!(
            title_heading(&events("# Other\n\nText.\n"), "Guide"),
            None
        );
        assert_eq!(
            title_heading(&events("## Guide\n"), "Guide"),
            None
        );
        assert_eq!(
            title_heading(&events("Intro.\n\n# Guide\n"), "Guide"),
            None
        );
    }
}
