//! The order of the parts of one component. A project decides it for the
//! components it declares, so an open order is a mistake it can correct. For
//! a component that GraphArch made it is no reason to end a build: the parts
//! get an order that every build repeats, and an issue says so.
use {
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::is_identity,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        namespace::term,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

const CODE: &str = "undecided-order";
/// Most parts one message lists.
const LISTED: usize = 8;
/// Most characters of a part's first line that a message shows.
const LINE: usize = 60;

/// The parts of one component, in order.
pub(super) struct PartOrder<'a> {
    view:      &'a RevisionView,
    component: &'a NamedNode,
    // bounded: PUBLICATION_ENTRIES.
    parts:     Vec<(Option<u32>, NamedNode)>,
    open:      bool,
}

impl<'a> PartOrder<'a> {
    pub(super) fn new(
        view: &'a RevisionView,
        component: &'a NamedNode,
        mut parts: Vec<(Option<u32>, NamedNode)>,
    ) -> Self {
        parts.sort();
        let open = parts.len() > 1 &&
            (parts[0].0.is_none() ||
                parts.windows(2).any(|pair| pair[0].0 == pair[1].0));
        Self { view, component, parts, open }
    }

    /// Report an open order: as an error when the project declares the
    /// component, and otherwise as an issue of the plan.
    pub(super) async fn check(&self) -> Result<Option<UndecidedOrder>> {
        if !self.open {
            return Ok(None);
        }
        if !is_identity(self.component) {
            bail!(self.explain().await?);
        }
        let mut files = BTreeSet::new(); // bounded: LISTED.
        let mut parts = Vec::new(); // bounded: LISTED.
        for (_, part) in self.undecided().into_iter().take(LISTED) {
            files.extend(self.page_file(part).await?);
            parts.push(self.first_line(part).await?);
        }
        Ok(Some(UndecidedOrder {
            component: self.component.clone(),
            files,
            parts,
        }))
    }

    /// The parts with their orders. Parts without a decided order get their
    /// position, because a renderer has nothing else that stays the same.
    pub(super) fn into_parts(self) -> Vec<(Option<u32>, NamedNode)> {
        if !self.open {
            return self.parts;
        }
        (0_u32..)
            .zip(self.parts)
            .map(|(position, (_, part))| (Some(position), part))
            .collect() // bounded: PUBLICATION_ENTRIES.
    }

    /// The parts without an order, and those that share theirs.
    fn undecided(&self) -> Vec<&(Option<u32>, NamedNode)> {
        let mut uses = BTreeMap::new(); // bounded: PUBLICATION_ENTRIES.
        for (order, _) in &self.parts {
            *uses.entry(order).or_insert(0_usize) += 1;
        }
        self.parts
            .iter()
            .filter(|(order, _)| order.is_none() || uses[order] > 1)
            .collect() // bounded: PUBLICATION_ENTRIES.
    }

    /// The error of a component the project declares: its file, the values
    /// that leave the order open, and what to do.
    async fn explain(&self) -> Result<String> {
        let component = self.component;
        let title = match self
            .view
            .optional_by(
                component,
                &NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
            )
            .await?
        {
            Some(Term::Literal(title)) => format!("\"{}\" ", title.value()),
            _ => String::new(),
        };
        let mut message = match self.file(component, "fragment").await? {
            Some(file) => format!("{file}: "),
            None => String::new(),
        };
        message.push_str(&format!(
            "nothing decides which part of the ga:Component \
             {title}({component}) comes first:"
        ));
        let undecided = self.undecided();
        let mut sections = false;
        for (order, part) in undecided.iter().take(LISTED) {
            let order = match order {
                Some(order) => format!("ga:order {order}"),
                None => "no ga:order".to_owned(),
            };
            let file = self.file(part, "body").await?;
            message.push_str(&format!(
                "\n  {part}{} has {order}",
                file.map(|file| format!(" from {file}")).unwrap_or_default()
            ));
            sections |=
                self.view.optional(part, "derivedFrom").await?.is_some();
        }
        if undecided.len() > LISTED {
            message.push_str(&format!(
                "\n  and {} more",
                undecided.len() - LISTED
            ));
        }
        message.push_str(
            if sections {
                // The place of a section in its page is its order already.
                "\nGive each part a ga:Component of its own, with a \
                 ga:Placement that has a different ga:order"
            } else {
                "\nGive each part a different ga:order"
            },
        );
        Ok(message)
    }

    /// The file that states `property` of `subject`.
    async fn file(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Result<Option<String>> {
        Ok(
            match self.view.stated_in(subject, property).await? {
                Some(source) => Some(self.view.location_of(&source).await?),
                None => None,
            },
        )
    }

    /// The files of the pages that `part` is on.
    async fn page_file(&self, part: &NamedNode) -> Result<Vec<String>> {
        let page = self
            .view
            .pattern(&format!("{part} {} ?page", term("partOf")), 0);
        let path = self
            .view
            .pattern(&format!("?page {} ?path", term("sourcePath")), 1);
        let mut rows = self
            .view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?path WHERE {{ {page} {path} }} ORDER BY \
                 ?path LIMIT {LISTED}"
            ))
            .await?;
        let mut files = Vec::new(); // bounded: LISTED.
        while let Some(row) = rows.next().await? {
            if let Term::Literal(path) = &row["path"] {
                files.push(path.value().to_owned());
            }
        }
        Ok(files)
    }

    /// The first line of the text of `part`, by which a reader finds it.
    async fn first_line(&self, part: &NamedNode) -> Result<String> {
        let Some(Term::Literal(body)) =
            self.view.optional(part, "body").await?
        else {
            return Ok(part.to_string());
        };
        Ok(body
            .value()
            .lines()
            .map(|line| line.trim_matches(['#', '>', ' ']))
            .find(|line| !line.is_empty())
            .map_or_else(
                || part.to_string(),
                |line| {
                    format!(
                        "\"{}\"",
                        line.chars().take(LINE).collect::<String>()
                    )
                },
            ))
    }
}

/// A component GraphArch made, whose parts it had to put in an order.
pub(super) struct UndecidedOrder {
    component: NamedNode,
    files:     BTreeSet<String>, // bounded: LISTED for each listed part.
    parts:     Vec<String>,      // bounded: LISTED.
}

impl UndecidedOrder {
    pub(super) fn component(&self) -> &NamedNode { &self.component }

    pub(super) fn issue(&self, project: &str) -> Diagnostic {
        let files: Vec<_> = self.files.iter().map(String::as_str).collect(); // bounded: `files`.
        let page = if files.is_empty() {
            String::new()
        } else {
            format!(" of {}", files.join(", "))
        };
        let mut issue = Diagnostic::new(
            Severity::Warning,
            CODE,
            format!(
                "GraphArch does not know which part of the page{page} comes \
                 first: {}. The page has all of them, in an order that is \
                 the same in every build",
                self.parts.join(", ")
            ),
            project,
        )
        .suggest(
            "This is a mistake in GraphArch, not in your files. Report it at \
             https://github.com/EKGF/grapharch/issues",
        );
        issue.location = self.files.first().map(SourceLocation::file);
        issue
    }
}

#[cfg(test)]
mod tests;
