//! What every use case page is written from.
use {
    super::{
        authored::Authored,
        beneath::Beneath,
        contents::{Contents, implementations},
        evidence,
        facts::{Facts, anonymous},
        kind::{Kind, Part},
        layout::Layout,
        model::Model,
        object::Object,
        order::Order,
        reach::Reach,
        routes::{ROOT, relative},
        sentence::Sentence,
        standing::Standing,
        text::{LinkTargets, cell},
        things::Things,
        vocabulary::{
            COMPANION,
            DATASET,
            DEFINED_IN,
            FILE_PATH,
            STORY_PERSONA,
            WORKFLOW,
        },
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

/// Where a list of everything is when an authored page has its address: no
/// slug is `-`, so this is never the address of a thing.
const ASIDE: &str = "-/all/";

/// Stories one table cell names before it counts the others.
pub(super) const MAX_NAMED: usize = 12;

/// What the pages are about, as it was read.
pub(super) struct Subject<'a> {
    pub(super) facts:    &'a Facts,
    pub(super) model:    &'a Model,
    // bounded: the use cases.
    pub(super) contents: &'a BTreeMap<NamedNode, Contents>,
    pub(super) things:   &'a Things,
    pub(super) evidence: &'a evidence::Graph,
}

pub(super) struct Site<'a> {
    pub(super) facts:          &'a Facts,
    pub(super) model:          &'a Model,
    // bounded: the use cases.
    pub(super) contents:       &'a BTreeMap<NamedNode, Contents>,
    pub(super) things:         &'a Things,
    pub(super) evidence:       &'a evidence::Graph,
    /// The page each claimed Markdown file is shown on, by file path.
    // bounded: one per collected file.
    pub(super) shown: BTreeMap<String, String>,
    pub(super) links:          Option<SourceLinks>,
    /// The file that states the Markdown description of a resource.
    // bounded: the described resources.
    pub(super) origins: BTreeMap<NamedNode, String>,
    /// The route of the list of all use cases.
    pub(super) root:           String,
    /// The route of the list of all data elements.
    pub(super) elements:       String,
    /// What the use cases beneath each one have.
    pub(super) beneath:        Beneath<'a>,
    /// Each use case followed by those beneath it.
    pub(super) order:          Order<'a>,
    /// How complete each use case and everything beneath it is.
    pub(super) standing:       Standing<'a>,
    /// The stories of the outcomes and of the personas.
    pub(super) reach_outcomes: Reach<'a>,
    pub(super) reach_personas: Reach<'a>,
    /// The kinds whose parts are together on one page.
    // bounded: the kinds.
    together: BTreeSet<Kind>,
    /// The things the website has no room for, which have no page.
    // bounded: the use cases and what they share.
    left_out: BTreeSet<NamedNode>,
}

impl<'a> Site<'a> {
    pub(super) async fn read(
        view: &RevisionView,
        project: &NamedNode,
        authored: &Authored,
        origins: BTreeMap<NamedNode, String>,
        Subject { facts, model, contents, things, evidence }: Subject<'a>,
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
        let list = |route: &str| {
            match authored.at(route) {
                Some(_) => format!("{route}{ASIDE}"),
                None => route.to_owned(),
            }
        };
        let order = Order::new(model);
        let standing = Standing::new(facts, model, contents, &order);
        let beneath = Beneath::new(model, contents, &order, |kind, thing| {
            Self::linked(facts, kind, thing)
        });
        Ok(Self {
            facts,
            model,
            contents,
            things,
            evidence,
            shown,
            links: SourceLinks::read_from_root(view, project).await?,
            origins,
            root: list(ROOT),
            elements: list(evidence::INDEX_ROUTE),
            beneath,
            reach_outcomes: Reach::of(&order, contents, |contents| {
                &contents.outcomes
            }),
            reach_personas: Reach::of(&order, contents, |contents| {
                &contents.personas
            }),
            standing,
            order,
            together: BTreeSet::new(),
            left_out: BTreeSet::new(),
        })
    }

    /// What the row of a thing from beneath links with it and its use cases.
    pub(super) fn linked(
        facts: &'a Facts,
        kind: Kind,
        thing: &NamedNode,
    ) -> Vec<&'a NamedNode> {
        if kind != Kind::Story {
            return Vec::new();
        }
        // bounded: MAX_NAMED.
        facts.nodes(thing, STORY_PERSONA).take(MAX_NAMED).collect()
    }

    /// Give the things that `layout` has room for their pages, and lead the
    /// links to a file to the page of what it defines or describes.
    pub(super) fn place(&mut self, layout: &Layout) {
        self.together = layout.together().collect();
        for short in layout.short() {
            let mut things: Vec<&NamedNode> = match short.kind {
                Kind::UseCase => self.model.cases.keys().collect(),
                Kind::Story => self.model.stories.keys().collect(),
                kind => {
                    self.things
                        .of(kind)
                        .map(|thing| &thing.object.iri)
                        .collect()
                },
            }; // bounded: the things of one kind.
            // The identity of a blank node is not the same in every build.
            things.sort_by_cached_key(|iri| {
                (anonymous(iri), self.facts.identity(iri))
            });
            self.left_out
                .extend(things.into_iter().skip(short.things).cloned());
        }
        let owners = self
            .model
            .cases
            .values()
            .map(|case| &case.object)
            .chain(self.model.stories.values().map(|story| &story.object))
            .filter(|object| !self.left_out.contains(&object.iri));
        for Object { iri: owner, route, .. } in owners {
            for property in [COMPANION, DEFINED_IN] {
                for file in self.facts.nodes(owner, property) {
                    if let Some(path) = self.facts.text(file, FILE_PATH) {
                        self.shown
                            .entry(path.to_owned())
                            .or_insert_with(|| format!("{route}index.md"));
                    }
                }
            }
        }
    }

    /// Whether each part of a thing of `kind` has a page of its own.
    pub(super) fn apart(&self, kind: Kind) -> bool {
        !self.together.contains(&kind)
    }

    /// The link from the overview of `object` to its `part`: a page, or a
    /// section of the same page.
    pub(super) fn section(&self, object: &Object, part: Part) -> String {
        if self.apart(object.kind) {
            format!("{}index.md", part.segment())
        } else {
            format!("#{}", part.segment().trim_matches(['-', '/']))
        }
    }

    /// What sort of thing `iri` is, for the badge beside its name.
    pub(super) fn badge(&self, iri: &NamedNode) -> Option<String> {
        if let Some(object) = self.described(iri) {
            return Some(
                object
                    .badge
                    .clone()
                    .unwrap_or_else(|| object.kind.badge().to_owned()),
            );
        }
        [(DATASET, "Dataset"), (WORKFLOW, "Workflow")]
            .iter()
            .find(|(class, _)| self.facts.is_a(iri, class))
            .map(|(_, name)| (*name).to_owned())
    }

    /// The stereotype of `iri`, for the badge beside its name where the kind
    /// of thing it is goes without saying.
    pub(super) fn stereotype(&self, iri: &NamedNode) -> Option<String> {
        let object = self.described(iri)?;
        object.badge.clone().filter(|badge| {
            object.kind == Kind::UseCase || badge != object.kind.badge()
        })
    }

    /// Whether `object` has a page.
    pub(super) fn has_page(&self, object: &Object) -> bool {
        !self.left_out.contains(&object.iri)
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
    pub(super) fn object(&self, iri: &NamedNode) -> Option<&Object> {
        self.described(iri).filter(|object| self.has_page(object))
    }

    /// The use case, story or shared thing `iri`, with a page or without.
    fn described(&self, iri: &NamedNode) -> Option<&Object> {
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
        self.first_names(
            iris.into_iter().map(|iri| (iri, None)),
            MAX_NAMED,
            route,
        )
    }

    /// The names of at most `most` things, each with what is said about it.
    pub(super) fn first_names<'b>(
        &self,
        iris: impl IntoIterator<Item = (&'b NamedNode, Option<&'static str>)>,
        most: usize,
        route: &str,
    ) -> String {
        let mut names = Vec::new(); // bounded: `most`.
        let mut rest = 0;
        for (iri, said) in iris {
            if names.len() < most {
                let name = self.name(iri, route);
                names.push(match said {
                    Some(said) => format!("{name} ({said})"),
                    None => name,
                });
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

    /// The sentence of `iri`, when that is a story, in words alone.
    pub(super) fn sentence(&self, iri: &NamedNode) -> Option<String> {
        self.model
            .stories
            .contains_key(iri)
            .then(|| Sentence::of(self, iri))?
            .map(|sentence| sentence.words())
    }

    /// The plain description or the subtitle, for one table cell; of a story
    /// its sentence.
    pub(super) fn summary(&self, iri: &NamedNode) -> String {
        if let Some(sentence) = self.sentence(iri) {
            return sentence;
        }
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
