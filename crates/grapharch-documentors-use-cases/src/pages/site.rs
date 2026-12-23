//! What every use case page is written from.
use {
    super::{
        contents::{Contents, implementations},
        evidence,
        facts::Facts,
        kind::{Kind, Part},
        model::Model,
        object::Object,
        routes::relative,
        text::{LinkTargets, cell},
        things::Things,
        vocabulary::{COMPANION, DEFINED_IN, FILE_PATH},
    },
    anyhow::Result,
    grapharch_core::{
        namespace::term,
        source_link::SourceLinks,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

/// Stories one table cell names before it counts the others.
const MAX_NAMED: usize = 12;

pub(super) struct Site<'a> {
    pub(super) facts:    &'a Facts,
    pub(super) model:    &'a Model,
    // bounded: the use cases.
    pub(super) contents: &'a BTreeMap<NamedNode, Contents>,
    pub(super) things:   &'a Things,
    pub(super) evidence: &'a evidence::Graph,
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
        contents: &'a BTreeMap<NamedNode, Contents>,
        things: &'a Things,
        evidence: &'a evidence::Graph,
    ) -> Result<Self> {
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
            .map(|case| &case.object)
            .chain(model.stories.values().map(|story| &story.object));
        for Object { iri: owner, route, .. } in owners {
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
            contents,
            things,
            evidence,
            shown,
            links: SourceLinks::read_from_root(view, project).await?,
        })
    }

    pub(super) fn targets(&self) -> LinkTargets<'_> {
        LinkTargets { pages: &self.shown, links: self.links.as_ref() }
    }

    /// Whether the website says anything about `part` of things of `kind`:
    /// one without use cases says nothing about where they are used.
    pub(super) fn tells(&self, kind: Kind, part: Part) -> bool {
        !self.model.cases.is_empty() ||
            kind != Kind::DataElement ||
            !matches!(part, Part::UseCases | Part::Stories)
    }

    /// What has a page of its own at `iri`.
    fn object(&self, iri: &NamedNode) -> Option<&Object> {
        self.model
            .cases
            .get(iri)
            .map(|case| &case.object)
            .or_else(|| self.model.stories.get(iri).map(|story| &story.object))
            .or_else(|| self.things.get(iri).map(|thing| &thing.object))
    }

    /// The name of `iri`, linked to its page, or else to the file of the
    /// repository that defines it.
    pub(super) fn name(&self, iri: &NamedNode, route: &str) -> String {
        if let Some(object) = self.object(iri) {
            return link(&object.title, route, &object.route);
        }
        let title = cell(&self.facts.title(iri));
        match self
            .facts
            .nodes(iri, DEFINED_IN)
            .find_map(|file| self.href(file))
        {
            Some(href) => format!("[{title}]({href})"),
            None => title,
        }
    }

    /// `iris` in the order of their titles, each once.
    pub(super) fn by_title<'b>(
        &self,
        iris: impl IntoIterator<Item = &'b NamedNode>,
    ) -> Vec<&'b NamedNode> {
        let mut iris: Vec<&NamedNode> = iris
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(); // bounded: the caller's list.
        iris.sort_by_cached_key(|iri| self.facts.title(iri).to_lowercase());
        iris
    }

    /// The implementations of a story that state its query.
    pub(super) fn queries(
        &self,
        story: &NamedNode,
    ) -> impl Iterator<Item = &NamedNode> {
        implementations(self.facts, story)
            .into_iter()
            .filter(|implementation| self.facts.has_query(implementation))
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

    /// The address of the repository file `distribution` stands for.
    fn href(&self, distribution: &NamedNode) -> Option<String> {
        let path = self.facts.text(distribution, FILE_PATH)?;
        self.links.as_ref()?.href("", path).ok()
    }

    /// The repository file `distribution` stands for.
    pub(super) fn file(&self, distribution: &NamedNode) -> Option<String> {
        let path = self.facts.text(distribution, FILE_PATH)?;
        Some(match self.href(distribution) {
            Some(href) => format!("[{}]({href})", cell(path)),
            None => super::text::code(path),
        })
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
