//! Whether Markdown headings that skip a level fail a publication.
//!
//! MkDocs renders `## A` followed by `#### B` as written. GraphArch's PDF
//! outline and section numbering need every heading to be at most one level
//! deeper than its parent. Configured publications therefore reject a skipped
//! level. Imported MkDocs sites and zero-configuration builds declare
//! `ga:LenientHeadings`: the website keeps the authored levels, and the
//! outline maps each heading to the depth of its nearest shallower ancestor
//! plus one, with a typed warning.
use {
    anyhow::{Result, bail, ensure},
    pulldown_cmark::{Event, HeadingLevel, Tag, TagEnd},
};

/// Project property selecting the heading policy.
pub(crate) const POLICY_SETTING: &str = "headingPolicy";

/// Stable diagnostic code of a heading whose outline level was mapped.
pub(crate) const SKIPPED_LEVEL_CODE: &str = "markdown-heading-level-skipped";

/// Whether a heading that skips an intermediate level fails the build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HeadingPolicy {
    /// Reject a skipped heading level (configured publications).
    #[default]
    Strict,
    /// Keep the authored levels and map the outline, with a warning
    /// (MkDocs imports and zero-configuration builds, unless `--strict`).
    Lenient,
}

impl HeadingPolicy {
    /// The policy `project` declares: `ga:LenientHeadings` or the default
    /// `ga:StrictHeadings`.
    pub(crate) async fn read(
        view: &crate::publication::view::RevisionView,
        project: &oxrdf::NamedNode,
    ) -> Result<Self> {
        match view.optional(project, POLICY_SETTING).await? {
            None => Ok(Self::Strict),
            Some(oxrdf::Term::NamedNode(node))
                if node == crate::publication::term(Self::Lenient.term()) =>
            {
                Ok(Self::Lenient)
            },
            Some(oxrdf::Term::NamedNode(node))
                if node == crate::publication::term(Self::Strict.term()) =>
            {
                Ok(Self::Strict)
            },
            Some(other) => {
                bail!(
                    "ga:{POLICY_SETTING} must be ga:StrictHeadings or \
                     ga:LenientHeadings, not {other}"
                )
            },
        }
    }

    /// The policy's individual in the GraphArch vocabulary.
    pub(crate) const fn term(self) -> &'static str {
        match self {
            Self::Strict => "StrictHeadings",
            Self::Lenient => "LenientHeadings",
        }
    }

    /// Check the heading levels of one fragment's `events`, whose shallowest
    /// heading is `base_level`. Under the lenient policy a skipped level is
    /// reported and the heading events are rewritten to well-formed outline
    /// levels.
    pub(crate) fn apply(
        self,
        fragment: &oxrdf::NamedNode,
        base_level: usize,
        events: &mut [Event<'_>],
    ) -> Result<()> {
        // bounded: at most six open heading levels.
        let mut open: Vec<usize> = Vec::new();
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
                        ensure!(
                            self == Self::Lenient,
                            "Markdown headings skip an intermediate level"
                        );
                        tracing::warn!(
                            code = SKIPPED_LEVEL_CODE,
                            fragment = fragment.as_str(),
                            "Markdown heading H{authored} skips an \
                             intermediate level in {fragment}; the website \
                             keeps it as authored and the PDF outline places \
                             it at level {outline}"
                        );
                    }
                    previous_depth = depth;
                    let target = Self::level(base_level + outline - 1)?;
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
        Ok(())
    }

    fn level(value: usize) -> Result<HeadingLevel> {
        HeadingLevel::try_from(value).map_err(|_| {
            anyhow::anyhow!("heading level {value} is outside H1 to H6")
        })
    }
}

#[cfg(test)]
mod tests {
    use {
        super::HeadingPolicy,
        pulldown_cmark::{Event, Parser, Tag},
    };

    fn levels(
        markdown: &str,
        policy: HeadingPolicy,
    ) -> anyhow::Result<Vec<u8>> {
        let mut events: Vec<Event<'_>> = Parser::new(markdown).collect();
        let fragment = oxrdf::NamedNode::new_unchecked("urn:test:fragment");
        policy.apply(&fragment, 2, &mut events)?;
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
    fn strict_policy_rejects_a_skipped_level() {
        assert!(levels("## A\n\n#### B\n", HeadingPolicy::Strict).is_err());
    }

    #[test]
    fn lenient_policy_maps_skipped_levels_to_a_well_formed_outline()
    -> anyhow::Result<()> {
        assert_eq!(
            levels(
                "## A\n\n#### B\n\n#### C\n\n### D\n\n##### E\n\n## F\n",
                HeadingPolicy::Lenient
            )?,
            [2, 3, 3, 3, 4, 2]
        );
        Ok(())
    }

    #[test]
    fn well_formed_headings_are_unchanged() -> anyhow::Result<()> {
        let markdown = "## A\n\n### B\n\n#### C\n\n## D\n";
        assert_eq!(levels(markdown, HeadingPolicy::Strict)?, [
            2, 3, 4, 2
        ]);
        assert_eq!(levels(markdown, HeadingPolicy::Lenient)?, [
            2, 3, 4, 2
        ]);
        Ok(())
    }
}
