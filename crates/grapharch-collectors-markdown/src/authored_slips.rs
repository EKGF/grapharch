//! What a page writes in a way that GraphArch shows differently: slips in
//! admonitions and tabs, and diagrams that stay code. The page is published,
//! and an issue names the line of its file.
use {
    super::material_blocks::Reading,
    anyhow::Result,
    grapharch_core::{
        dataset::identity,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        quality_result::QualityResult,
    },
    oxrdf::{NamedNode, Quad},
    pulldown_cmark::{CodeBlockKind, Event, Parser, Tag},
    std::{collections::BTreeSet, ops::RangeInclusive},
};

/// The languages of code fences that other tools draw. GraphArch draws a
/// `mermaid` fence itself.
const DRAWN_ELSEWHERE: [&str; 17] = [
    "actdiag",
    "blockdiag",
    "bpmn",
    "d2",
    "ditaa",
    "dot",
    "erd",
    "graphviz",
    "nomnoml",
    "nwdiag",
    "pikchr",
    "plantuml",
    "puml",
    "seqdiag",
    "structurizr",
    "svgbob",
    "wavedrom",
];

/// The text of one file, as its author wrote it.
pub(super) struct AuthoredSlips<'a> {
    /// The fragment that shows the text.
    pub fragment: &'a NamedNode,
    /// The name of the file in a report.
    pub file:     &'a str,
    pub source:   &'a str,
}

impl AuthoredSlips<'_> {
    /// Whether the Markdown `body` can have something to report, so that most
    /// pages need no second look at their file.
    pub(super) fn possible(body: &str) -> bool {
        // Collection replaced what it understood by a boundary of this kind.
        ["!!! ", "??? ", "???+ ", "=== ", "admonition", "alternative"]
            .iter()
            .any(|mark| body.contains(mark)) ||
            !Self::diagrams(body).is_empty()
    }

    /// The issues of `lines` of the file, whose Markdown became `body`.
    pub(super) fn quads(
        &self,
        body: &str,
        lines: &RangeInclusive<usize>,
    ) -> Result<Vec<Quad>> {
        // What makes the whole text unreadable is an error of the page, which
        // its own collection reports.
        let reading = Reading::of(self.source).unwrap_or_default();
        let mut quads = Vec::new(); // bounded: the slips of one capped file.
        for slip in &reading.slips {
            if lines.contains(&slip.line) {
                quads.extend(self.issue(
                    "admonition-mistake",
                    &format!("In this block, {}.", slip.message),
                    Some(slip.line),
                )?);
            }
        }
        for language in Self::diagrams(body) {
            let line = reading
                .fences
                .iter()
                .find(|fence| {
                    fence.language == language && lines.contains(&fence.line)
                })
                .map(|fence| fence.line);
            quads.extend(self.issue(
                "diagram-shown-as-code",
                &format!(
                    "GraphArch does not draw a {language} diagram that a page \
                     has in a code block; it is shown as code."
                ),
                line,
            )?);
        }
        Ok(quads)
    }

    fn issue(
        &self,
        code: &str,
        message: &str,
        line: Option<usize>,
    ) -> Result<Vec<Quad>> {
        let location = match line {
            Some(line) => SourceLocation::line(self.file, u32::try_from(line)?),
            None => SourceLocation::file(self.file),
        };
        let id = identity("authored-slip", &[
            self.fragment.as_str(),
            self.file,
            &line.unwrap_or_default().to_string(),
            message,
        ]);
        let issue = Diagnostic::new(
            Severity::Warning,
            code,
            message,
            self.fragment.as_str(),
        )
        .at(location);
        QualityResult::contributed(self.fragment, id, &issue)
    }

    /// The languages of the diagrams in `body` that stay code.
    fn diagrams(body: &str) -> BTreeSet<String> {
        Parser::new_ext(body, grapharch_core::markdown::options())
            .filter_map(|event| {
                match event {
                    Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(
                        info,
                    ))) => {
                        let language = info.split_whitespace().next()?;
                        DRAWN_ELSEWHERE
                            .contains(&language)
                            .then(|| language.to_owned())
                    },
                    _ => None,
                }
            })
            .collect() // bounded: DRAWN_ELSEWHERE.
    }
}
