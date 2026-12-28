//! Per-topic bodies, cross-links and a full module-tree overview.
use {
    super::{Index, Node},
    anyhow::Result,
    grapharch_core::{
        diagnostics::{Diagnostic, Severity},
        plain_text::PlainText,
        source_link::SourceLinks,
    },
    oxrdf::NamedNode,
    std::fmt::Write,
};
pub(super) fn code(text: &str) -> String {
    let n = text.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1;
    let tick = "`".repeat(n);
    format!(
        "{tick} {} {tick}",
        text.replace(['\r', '\n'], " ")
    )
}
/// Most Markdown of one code page.
const PAGE_BYTES: usize = 200 * 1024;

/// The Markdown of one page, whose lists end at the limit of a page.
struct PageText {
    text:   String, // bounded: PAGE_BYTES.
    unread: usize,
}

impl PageText {
    /// Room for the count of what a page leaves out.
    const RESERVE: usize = 1024;

    fn fits(&self, bytes: usize) -> bool {
        self.text.len() + bytes <= PAGE_BYTES - Self::RESERVE
    }

    /// Add `entry`, or `short` when only that fits, or count it.
    fn entry(&mut self, entry: &str, short: &str) {
        if self.fits(entry.len()) {
            self.text.push_str(entry);
        } else if self.fits(short.len()) {
            self.text.push_str(short);
        } else {
            self.unread += 1;
        }
    }

    /// Add as many lines of `text` as fit.
    fn lines(&mut self, text: &str) {
        for line in text.split_inclusive('\n') {
            if self.unread == 0 && self.fits(line.len()) {
                self.text.push_str(line);
            } else {
                self.unread += 1;
            }
        }
    }

    /// End a part of the page of which some `what` are left out.
    fn close(&mut self, what: &str, cut: &mut Vec<String>) {
        if self.unread > 0 {
            let note = format!("{} more {what} do not fit here", self.unread);
            self.text.push_str(&format!("\n\n{note}.\n"));
            cut.push(note);
            self.unread = 0;
        }
        self.text.push('\n');
    }
}

impl Node {
    /// The item's source location, linked when the forge has this revision.
    fn source_line(&self, links: Option<&SourceLinks>) -> Result<String> {
        let Some(links) = links.filter(|links| {
            !self.commit.is_empty() && links.matches_revision(&self.commit)
        }) else {
            return Ok(format!("Source {}\n\n", code(&self.source)));
        };
        let (path, line) = self
            .source
            .rsplit_once(':')
            .ok_or_else(|| anyhow::anyhow!("source location requires line"))?;
        let path = percent_encoding::utf8_percent_encode(
            path,
            percent_encoding::NON_ALPHANUMERIC,
        );
        let href = links.href("rust-source.md", &format!("{path}#L{line}"))?;
        Ok(format!(
            "Source [{}](<{href}>)\n\n",
            code(&self.source)
        ))
    }

    /// The section of this item on `page`, the page of its module.
    fn section(
        &self,
        page: &str,
        links: Option<&SourceLinks>,
    ) -> Result<String> {
        // Its comment is written among the names around the item, not those
        // of the page.
        let scope = self.observation.as_ref().map_or(page, NamedNode::as_str);
        let mut text = format!(
            "### {}\n\n{}\n\n",
            PlainText::new(&self.name).prose(),
            PlainText::new(&self.kind).prose()
        );
        if !self.signature.is_empty() {
            writeln!(text, "{}\n", code(&self.signature))?;
        }
        if !self.doc.is_empty() {
            writeln!(text, "{}\n", annotation(&self.doc, scope))?;
        }
        if !self.listing.is_empty() {
            writeln!(text, "{}\n", self.listing)?;
        }
        if !self.source.is_empty() {
            text.push_str(&self.source_line(links)?);
        }
        Ok(text)
    }
}

impl Index {
    /// The Markdown of the page of `node`, and an issue for what does not
    /// fit on it.
    pub(super) fn body(
        &self,
        node: &Node,
        links: Option<&SourceLinks>,
    ) -> Result<(String, Option<Diagnostic>)> {
        let mut head = format!("# {}\n\n", PlainText::new(&node.name).prose());
        if !node.language.is_empty() {
            if self.multilingual() {
                write!(head, "{} · ", node.language)?;
            }
            writeln!(head, "{}\n", PlainText::new(&node.kind).prose())?;
        }
        if !node.source.is_empty() {
            head.push_str(&node.source_line(links)?);
        }
        if !node.signature.is_empty() {
            writeln!(head, "{}\n", code(&node.signature))?;
        }
        if !node.doc.is_empty() {
            writeln!(head, "{}\n", annotation(&node.doc, &node.route))?;
        }
        let mut cut = Vec::new(); // bounded: the parts of one page.
        let mut body = PageText { text: String::new(), unread: 0 };
        body.lines(&head);
        body.close("lines of the description", &mut cut);
        if !node.listing.is_empty() {
            body.lines(&node.listing);
            body.close("lines", &mut cut);
        }
        let prefix = "../".repeat(node.route.matches('/').count());
        let mut groups = std::collections::BTreeMap::<&str, Vec<&Node>>::new(); // bounded by MAX_PAGES selected nodes.
        for route in self.children.get(&node.route).into_iter().flatten() {
            let child = &self.nodes[route];
            groups
                .entry(if child.module { "Modules" } else { &child.kind })
                .or_default()
                .push(child);
        }
        if node.kind == "overview" {
            groups.clear();
        }
        for (kind, children) in groups {
            let kind = PlainText::new(kind).prose();
            body.entry(&format!("## {kind}\n\n"), "");
            for child in children {
                let link = format!(
                    "- [{}](<{prefix}{}>)",
                    PlainText::new(&child.name).prose(),
                    child.route
                );
                let summary = if child.doc.is_empty() {
                    String::new()
                } else {
                    format!(
                        " — {}",
                        annotation(&child.doc, &child.route)
                            .split("\n\n")
                            .next()
                            .unwrap_or("")
                    )
                };
                body.entry(
                    &format!("{link}{summary}\n"),
                    &format!("{link}\n"),
                );
            }
            body.close("entries", &mut cut);
        }
        if !node.folded.is_empty() {
            body.entry("## Declarations\n\n", "");
            for item in &node.folded {
                body.entry(
                    &item.section(&node.route, links)?,
                    &format!(
                        "- {} {}\n",
                        PlainText::new(&item.kind).prose(),
                        code(&item.name)
                    ),
                );
            }
            body.close("declarations", &mut cut);
        }
        if node.kind == "overview" {
            body.lines("## Full module tree\n\n");
            self.tree(&node.route, &prefix, &mut body);
            body.close("modules", &mut cut);
        }
        let issue = (!cut.is_empty()).then(|| {
            Diagnostic::new(
                Severity::Warning,
                "code-page-too-large",
                format!(
                    "The page of {} {} is limited to {} KiB of Markdown: {}",
                    node.kind,
                    node.name,
                    PAGE_BYTES / 1024,
                    cut.join("; ")
                ),
                node.route.as_str(),
            )
            .at(node.location())
        });
        Ok((body.text, issue))
    }

    /// The modules beneath `parent`, level by level until the page is full,
    /// so every package is listed before its deeper modules.
    fn tree(&self, parent: &str, prefix: &str, body: &mut PageText) {
        let modules = |route: &str| {
            self.children
                .get(route)
                .into_iter()
                .flatten()
                .map(|route| &self.nodes[route])
                .filter(|child| child.module)
        };
        let line = |depth: usize, node: &Node| {
            format!(
                "{}- [{}](<{prefix}{}>)\n",
                "  ".repeat(depth),
                PlainText::new(&node.name).prose(),
                node.route
            )
        };
        // The levels that fit as a whole.
        let mut level: Vec<&Node> = modules(parent).collect(); // bounded: MAX_PAGES.
        let mut bytes = 0;
        let mut levels = 0;
        while !level.is_empty() {
            bytes += level
                .iter()
                .map(|node| line(levels, node).len())
                .sum::<usize>();
            if levels > 0 && !body.fits(bytes) {
                break
            }
            levels += 1;
            level =
                level.iter().flat_map(|node| modules(&node.route)).collect();
        }
        let mut pending: Vec<_> =
            modules(parent).map(|node| (0, node)).collect(); // bounded: MAX_PAGES.
        pending.reverse();
        while let Some((depth, node)) = pending.pop() {
            if depth == levels {
                body.unread += 1;
            } else {
                body.lines(&line(depth, node));
            }
            let at = pending.len();
            pending.extend(modules(&node.route).map(|node| (depth + 1, node)));
            pending[at..].reverse();
        }
    }
}

// Source comments are retained as evidence, not as GraphArch template input.
fn annotation(text: &str, scope: &str) -> String {
    grapharch_core::rustdoc::annotation(text, scope)
}
