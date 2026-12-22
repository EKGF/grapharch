//! The use cases as a website's PDF prints them: the whole tree, each use
//! case with a short description and a link to its page.
use {
    super::{
        facts::Facts,
        model::{Model, UseCase},
        quality::says,
        routes::ROOT,
        site::link,
        text::{cell, paragraph, summary},
    },
    oxrdf::NamedNode,
};

/// The use cases of a website, for readers of its PDF.
pub(super) struct PrintedUseCases<'a> {
    pub(super) facts: &'a Facts,
    pub(super) model: &'a Model,
}

impl PrintedUseCases<'_> {
    pub(super) fn markdown(&self) -> String {
        let mut body = format!(
            "{} and {}, each use case beneath the one it is part of. The \
             website documents each use case in full.\n\n",
            counted(self.model.cases.len(), "use case", "use cases"),
            counted(self.model.stories.len(), "story", "stories"),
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
        let indent = "    ".repeat(depth);
        let mut entry = format!(
            "{indent}- **{}**",
            link(&case.title, ROOT, &case.route)
        );
        if let Some(stereotype) = &case.stereotype {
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
            self.description(&case.iri)
        ));
        entry
    }

    /// One short paragraph that says what the use case is.
    fn description(&self, iri: &NamedNode) -> String {
        [self.facts.description(iri), self.facts.subtitle(iri)]
            .into_iter()
            .flatten()
            .map(str::to_owned)
            .chain(self.facts.markdown(iri).and_then(paragraph))
            .find(|text| says(text))
            .map_or_else(
                || "*Not described yet.*".to_owned(),
                |text| summary(&text),
            )
    }
}

fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}
