//! Markdown that GraphArch's outline-based outputs cannot represent as
//! authored, and how it is published anyway.
//!
//! MkDocs renders `## A` followed by `#### B` as written. GraphArch's PDF
//! outline and section numbering need every heading to be at most one level
//! deeper than its parent: the website keeps the authored levels, and the
//! outline maps each heading to the depth of its nearest shallower ancestor
//! plus one. Raw HTML has no representation in the shared PDF and website
//! Markdown and is dropped, keeping its Markdown content. Planning reports
//! both as quality issues (`MarkdownFindings`); rendering only applies the
//! fallback (`map_outline`).
use {
    crate::publication::core::diagnostics::{Diagnostic, Severity},
    anyhow::Result,
    pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd},
};

/// Stable diagnostic code of a heading whose outline level was mapped.
pub(crate) const SKIPPED_LEVEL_CODE: &str = "markdown-heading-level-skipped";

/// Stable diagnostic code of raw HTML dropped from Markdown.
pub(crate) const RAW_HTML_CODE: &str = "raw-html-dropped";

/// Map the headings of one fragment's `events`, whose shallowest heading is
/// `base_level`, to well-formed outline levels. Returns each heading that
/// skipped an intermediate level, with its authored and outline levels.
pub(crate) fn map_outline(
    base_level: usize,
    events: &mut [Event<'_>],
) -> Result<Vec<(usize, usize)>> {
    // bounded: at most six open heading levels.
    let mut open: Vec<usize> = Vec::new();
    // bounded: one entry per heading of a capped fragment.
    let mut skipped = Vec::new();
    let mut previous_depth = 0;
    let mut mapped = None;
    for event in events.iter_mut() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                let authored = *level as usize;
                let depth = authored - base_level + 1;
                while open.last().is_some_and(|last| *last >= authored) {
                    open.pop();
                }
                let outline = open.len() + 1;
                open.push(authored);
                if depth > previous_depth + 1 {
                    skipped.push((authored, outline));
                }
                previous_depth = depth;
                let target = level_of(base_level + outline - 1)?;
                mapped = Some(target);
                *level = target;
            },
            Event::End(TagEnd::Heading(level)) => {
                if let Some(target) = mapped.take() {
                    *level = target;
                }
            },
            _ => {},
        }
    }
    Ok(skipped)
}

fn level_of(value: usize) -> Result<HeadingLevel> {
    HeadingLevel::try_from(value).map_err(|_| {
        anyhow::anyhow!("heading level {value} is outside H1 to H6")
    })
}

/// The quality issues of one Markdown fragment body.
pub(crate) struct MarkdownFindings {
    // bounded: one entry per heading or HTML block of a capped fragment.
    issues: Vec<Diagnostic>,
}

impl MarkdownFindings {
    /// Inspect `body`; `reference` names the fragment's subject in the
    /// issues.
    pub(crate) fn inspect(body: &str, reference: &str) -> Result<Self> {
        // Supported spellings (line breaks, comments) are not issues.
        let mut events = crate::publication::core::markdown::semantic_events(
            Parser::new_ext(
                body,
                crate::publication::core::markdown::options(),
            )
            .collect(),
        );
        let base_level = events
            .iter()
            .filter_map(|event| {
                match event {
                    Event::Start(Tag::Heading { level, .. }) => {
                        Some(*level as usize)
                    },
                    _ => None,
                }
            })
            .min()
            .unwrap_or(1);
        let mut issues = Vec::new();
        for (authored, outline) in map_outline(base_level, &mut events)? {
            issues.push(
                Diagnostic::new(
                    Severity::Warning,
                    SKIPPED_LEVEL_CODE,
                    format!(
                        "Markdown heading H{authored} skips an intermediate \
                         level; the website keeps it as authored and the PDF \
                         outline places it at level {outline}"
                    ),
                    reference,
                )
                .suggest(
                    "Make each heading at most one level deeper than the \
                     heading before it",
                ),
            );
        }
        let html = events
            .iter()
            .filter_map(|event| {
                match event {
                    Event::Html(html) | Event::InlineHtml(html) => {
                        Some(html.trim().to_owned())
                    },
                    _ => None,
                }
            })
            .next();
        if let Some(html) = html {
            let excerpt: String = html.chars().take(80).collect();
            issues.push(
                Diagnostic::new(
                    Severity::Warning,
                    RAW_HTML_CODE,
                    format!(
                        "Raw HTML such as {excerpt} cannot be represented in \
                         the published Markdown or PDF; it is dropped and its \
                         Markdown content remains"
                    ),
                    reference,
                )
                .suggest(
                    "Replace the HTML with Markdown or a supported GraphArch \
                     construct",
                ),
            );
        }
        Ok(Self { issues })
    }

    /// The issues found, in source order.
    pub(crate) fn into_issues(self) -> Vec<Diagnostic> { self.issues }
}

#[cfg(test)]
mod tests {
    use {
        super::{MarkdownFindings, map_outline},
        pulldown_cmark::{Event, Parser, Tag},
    };

    fn levels(markdown: &str) -> anyhow::Result<Vec<u8>> {
        let mut events: Vec<Event<'_>> = Parser::new(markdown).collect();
        map_outline(2, &mut events)?;
        Ok(events
            .iter()
            .filter_map(|event| {
                match event {
                    Event::Start(Tag::Heading { level, .. }) => {
                        Some(*level as u8)
                    },
                    _ => None,
                }
            })
            .collect())
    }

    #[test]
    fn skipped_levels_map_to_a_well_formed_outline() -> anyhow::Result<()> {
        assert_eq!(
            levels("## A\n\n#### B\n\n#### C\n\n### D\n\n##### E\n\n## F\n")?,
            [2, 3, 3, 3, 4, 2]
        );
        Ok(())
    }

    #[test]
    fn well_formed_headings_are_unchanged() -> anyhow::Result<()> {
        assert_eq!(levels("## A\n\n### B\n\n#### C\n\n## D\n")?, [
            2, 3, 4, 2
        ]);
        Ok(())
    }

    #[test]
    fn findings_name_each_skip_and_raw_html_once() -> anyhow::Result<()> {
        let issues = MarkdownFindings::inspect(
            "## A\n\n#### B\n\n<div>x</div>\n\n<span>y</span>\n",
            "urn:page",
        )?
        .into_issues();
        let codes: Vec<_> = issues.iter().map(|i| i.code.as_str()).collect();
        assert_eq!(codes, [
            super::SKIPPED_LEVEL_CODE,
            super::RAW_HTML_CODE
        ]);
        assert!(
            MarkdownFindings::inspect(
                "# A\n\n## B\n\na<br>b\n\n<!-- note -->\n",
                "x"
            )?
            .into_issues()
            .is_empty()
        );
        Ok(())
    }
}
