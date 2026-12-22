//! What every use case page is written from.
use {
    super::{
        facts::Facts,
        model::Model,
        routes::relative,
        text::{LinkTargets, cell},
        vocabulary::{COMPANION, DEFINED_IN, FILE_PATH},
    },
    anyhow::Result,
    grapharch_core::{
        namespace::term,
        source_link::SourceLinks,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Stories one table cell names before it counts the others.
const MAX_NAMED: usize = 12;

pub(super) struct Site<'a> {
    pub(super) facts:    &'a Facts,
    pub(super) model:    &'a Model,
    /// The source path of each data element's own page.
    // bounded: one per data element.
    pub(super) elements: BTreeMap<NamedNode, String>,
    /// The page each claimed Markdown file is shown on, by file path.
    // bounded: one per collected file.
    pub(super) shown: BTreeMap<String, String>,
    pub(super) links:    Option<SourceLinks>,
}

impl<'a> Site<'a> {
    pub(super) async fn read(
        view: &RevisionView,
        project: &NamedNode,
        facts: &'a Facts,
        model: &'a Model,
    ) -> Result<Self> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?element ?path WHERE {{ {} }} ORDER BY \
                 ?element ?path",
                view.pattern(
                    &format!(
                        "?page {} {} ; {} ?path ; \
                         <http://purl.org/dc/terms/subject> ?element",
                        term("section"),
                        term("DataElementsSection"),
                        term("sourcePath")
                    ),
                    0
                )
            ))
            .await?;
        let mut elements = BTreeMap::new(); // bounded: one per data element.
        while let Some(row) = rows.next().await? {
            if let (Term::NamedNode(element), Term::Literal(path)) =
                (&row["element"], &row["path"])
            {
                elements.insert(element.clone(), path.value().to_owned());
            }
        }
        // Ordinary pages are found by their own path, a use case's or
        // story's documents and definitions by that thing's page.
        let mut shown = BTreeMap::new(); // bounded: one per collected file.
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?path WHERE {{ {} }}",
                view.pattern(
                    &format!(
                        "?page a {} ; {} ?path",
                        term("Page"),
                        term("sourcePath")
                    ),
                    0
                )
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            if let Term::Literal(path) = &row["path"] {
                shown.insert(path.value().to_owned(), path.value().to_owned());
            }
        }
        let owners = model
            .cases
            .values()
            .map(|case| (&case.iri, &case.route))
            .chain(
                model
                    .stories
                    .values()
                    .map(|story| (&story.iri, &story.route)),
            );
        for (owner, route) in owners {
            for property in [COMPANION, DEFINED_IN] {
                for file in facts.nodes(owner, property) {
                    if let Some(path) = facts.text(file, FILE_PATH) {
                        shown
                            .entry(path.to_owned())
                            .or_insert_with(|| format!("{route}index.md"));
                    }
                }
            }
        }
        Ok(Self {
            facts,
            model,
            elements,
            shown,
            links: SourceLinks::read_from_root(view, project).await?,
        })
    }

    pub(super) fn targets(&self) -> LinkTargets<'_> {
        LinkTargets { pages: &self.shown, links: self.links.as_ref() }
    }

    /// The name of `iri`, linked to its page when the website has one.
    pub(super) fn name(&self, iri: &NamedNode, route: &str) -> String {
        if let Some(case) = self.model.cases.get(iri) {
            return link(&case.title, route, &case.route);
        }
        if let Some(story) = self.model.stories.get(iri) {
            return link(&story.title, route, &story.route);
        }
        let title = self.facts.title(iri);
        match self.elements.get(iri) {
            Some(path) => {
                format!("[{}]({})", cell(&title), relative(route, path))
            },
            None => cell(&title),
        }
    }

    /// The names of several things, for one table cell.
    pub(super) fn names<'b>(
        &self,
        iris: impl IntoIterator<Item = &'b NamedNode>,
        route: &str,
    ) -> String {
        let mut names = Vec::new(); // bounded: MAX_NAMED.
        let mut rest = 0;
        for iri in iris {
            if names.len() < MAX_NAMED {
                names.push(self.name(iri, route));
            } else {
                rest += 1;
            }
        }
        if names.is_empty() {
            return "—".to_owned();
        }
        let mut names = names.join(", ");
        if rest > 0 {
            names.push_str(&format!(" and {rest} more"));
        }
        names
    }

    /// The repository file `distribution` stands for.
    pub(super) fn file(&self, distribution: &NamedNode) -> Option<String> {
        let path = self.facts.text(distribution, FILE_PATH)?;
        Some(
            match self
                .links
                .as_ref()
                .and_then(|links| links.href("", path).ok())
            {
                Some(href) => format!("[{}]({href})", cell(path)),
                None => super::text::code(path),
            },
        )
    }

    /// The plain or first Markdown description, for one table cell.
    pub(super) fn summary(&self, iri: &NamedNode) -> String {
        self.facts
            .description(iri)
            .or_else(|| self.facts.subtitle(iri))
            .map_or_else(|| "—".to_owned(), super::text::summary)
    }
}

/// A link to the page at `target` from the page at `route`.
pub(super) fn link(title: &str, route: &str, target: &str) -> String {
    format!(
        "[{}]({})",
        cell(title),
        relative(route, &format!("{target}index.md"))
    )
}
