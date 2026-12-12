//! Per-topic bodies, cross-links and a full module-tree overview.
use {
    super::{Index, Node},
    crate::publication::core::plain_text::PlainText,
    anyhow::{Result, ensure},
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
impl Index {
    pub(super) fn body(
        &self,
        node: &Node,
        links: Option<&crate::publication::core::source_link::SourceLinks>,
    ) -> Result<String> {
        let mut body = format!("# {}\n\n", PlainText::new(&node.name).prose());
        if !node.language.is_empty() {
            if self.multilingual() {
                write!(body, "{} · ", node.language)?;
            }
            writeln!(body, "{}\n", PlainText::new(&node.kind).prose())?;
        }
        if !node.source.is_empty() {
            if let Some(links) = links.filter(|l| {
                !node.commit.is_empty() && l.matches_revision(&node.commit)
            }) {
                let (path, line) =
                    node.source.rsplit_once(':').ok_or_else(|| {
                        anyhow::anyhow!("source location requires line")
                    })?;
                let path = percent_encoding::utf8_percent_encode(
                    path,
                    percent_encoding::NON_ALPHANUMERIC,
                );
                let href =
                    links.href("rust-source.md", &format!("{path}#L{line}"))?;
                writeln!(
                    body,
                    "Source [{}](<{href}>)\n",
                    code(&node.source)
                )?;
            } else {
                writeln!(body, "Source {}\n", code(&node.source))?;
            }
        }
        if !node.signature.is_empty() {
            writeln!(body, "{}\n", code(&node.signature))?;
        }
        if !node.doc.is_empty() {
            writeln!(body, "{}\n", annotation(&node.doc, &node.route))?;
        }
        if !node.listing.is_empty() {
            writeln!(body, "{}\n", node.listing)?;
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
            writeln!(body, "## {}\n", PlainText::new(kind).prose())?;
            for child in children {
                writeln!(
                    body,
                    "- [{}](<{prefix}{}>){}",
                    PlainText::new(&child.name).prose(),
                    child.route,
                    if child.doc.is_empty() {
                        String::new()
                    } else {
                        format!(
                            " — {}",
                            annotation(&child.doc, &child.route)
                                .split("\n\n")
                                .next()
                                .unwrap_or("")
                        )
                    }
                )?;
            }
            body.push('\n');
        }
        if node.kind == "overview" {
            body.push_str("## Full module tree\n\n");
            self.tree(&node.route, &prefix, 0, &mut body)?;
        }
        ensure!(
            body.len() <= 200 * 1024,
            "code page exceeds 200 KiB: {}",
            node.route
        );
        Ok(body)
    }

    fn tree(
        &self,
        parent: &str,
        prefix: &str,
        depth: usize,
        body: &mut String,
    ) -> Result<()> {
        ensure!(depth <= 64, "code module depth exceeds 64");
        for route in self.children.get(parent).into_iter().flatten() {
            let child = &self.nodes[route];
            if !child.module {
                continue;
            }
            writeln!(
                body,
                "{}- [{}](<{prefix}{}>)",
                "  ".repeat(depth),
                PlainText::new(&child.name).prose(),
                child.route
            )?;
            self.tree(&child.route, prefix, depth + 1, body)?;
        }
        Ok(())
    }
}

// Source comments are retained as evidence, not as GraphArch template input.
fn annotation(text: &str, scope: &str) -> String {
    crate::publication::core::rustdoc::annotation(text, scope)
}
