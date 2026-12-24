//! The use cases as a website's PDF prints them: the whole tree, each use
//! case with a short description and a link to its page.
use {
    super::{
        facts::Facts,
        model::{Model, UseCase},
        outline::{brief, counted, counts},
        site::link,
        text::cell,
    },
    oxrdf::NamedNode,
};

/// Characters of a printed description.
const LONGEST: usize = 240;

/// Levels of the printed tree that are indented. Those beneath are as far as
/// the last of these and name their level, because a line needs some width
/// and Typst reads only so many lists in each other.
const LEVELS: usize = 16;

/// The use cases of a website, for readers of its PDF.
pub(super) struct PrintedUseCases<'a> {
    pub(super) facts: &'a Facts,
    pub(super) model: &'a Model,
    /// The route of the page that prints them.
    pub(super) route: &'a str,
}

impl PrintedUseCases<'_> {
    pub(super) fn markdown(&self) -> String {
        let mut body = format!(
            "{}, each use case beneath the one it is part of. The website \
             documents each use case in full.\n\n",
            counts(self.model.cases.len(), self.model.stories.len()),
        );
        let mut pending: Vec<(usize, &NamedNode)> =
            self.model.roots.iter().rev().map(|iri| (0, iri)).collect(); // bounded: the use cases.
        while let Some((depth, iri)) = pending.pop() {
            let Some(case) = self.model.cases.get(iri) else {
                continue
            };
            body.push_str(&self.entry(depth, case));
            pending
                .extend(case.children.iter().rev().map(|iri| (depth + 1, iri)));
        }
        if !self.model.unclaimed.is_empty() {
            body.push_str(&format!(
                "\n{} without a use case.\n",
                counted(self.model.unclaimed.len(), "story", "stories")
            ));
        }
        body
    }

    fn entry(&self, depth: usize, case: &UseCase) -> String {
        let indent = "    ".repeat(depth.min(LEVELS - 1));
        let mut entry = format!(
            "{indent}- **{}**",
            link(&case.object.title, self.route, &case.object.route)
        );
        if depth >= LEVELS {
            entry.push_str(&format!(" · level {}", depth + 1));
        }
        if let Some(stereotype) = &case.object.badge {
            entry.push_str(&format!(" · {}", cell(stereotype)));
        }
        if !case.stories.is_empty() {
            entry.push_str(&format!(
                " · {}",
                counted(case.stories.len(), "story", "stories")
            ));
        }
        entry.push_str(&format!(
            "\\\n{indent}  {}\n",
            brief(self.facts, &case.object.iri, LONGEST)
        ));
        entry
    }
}
