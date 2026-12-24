//! The rail of a page: the list of parts of the thing it is about, which
//! every page of that thing shows.
use {
    super::{
        catalog::{Catalog, Page},
        chapters::Chapters,
        markdown::Heading,
    },
    anyhow::{Result, ensure},
    grapharch_core::{
        dataset::Rows,
        namespace::{NAMESPACE, term},
    },
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Most entries of one rail.
const MAX_ENTRIES: usize = 64;
/// Most states of one thing.
const MAX_STATES: usize = 16;

/// The styles of rails, title badges and trees.
pub(super) const CSS: &str = include_str!("page_rail.css");

/// Brings the current entry of a scrolling rail or tree into view.
const SCRIPT: &str = include_str!("page_rail.js");

const LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";

/// One entry of a rail.
#[derive(Default)]
struct Entry {
    order: u32,
    label: String,
    count: Option<String>,
    note:  Option<String>,
    /// The page of the entry, which the website may not have.
    page:  Option<String>,
}

impl Entry {
    fn state(&mut self, property: &str, value: &Term) {
        let text = match value {
            Term::Literal(value) => value.value(),
            Term::NamedNode(value) => value.as_str(),
            _ => return,
        };
        match property.strip_prefix(NAMESPACE).unwrap_or(property) {
            LABEL => text.clone_into(&mut self.label),
            "sectionOrder" => self.order = text.parse().unwrap_or(u32::MAX),
            "entryCount" => self.count = Some(text.to_owned()),
            "entryNote" => self.note = Some(text.to_owned()),
            "entryPage" => self.page = Some(text.to_owned()),
            _ => {},
        }
    }
}

/// A state that a thing is in.
#[derive(Clone, Default)]
struct State {
    label: String,
    phase: Option<String>,
    /// The position of the phase in the lifecycle.
    order: Option<usize>,
}

impl State {
    /// Phases that have a colour of their own.
    const TONES: usize = 4;

    fn state(&mut self, property: &str, value: &Term) {
        let Term::Literal(value) = value else { return };
        match property.strip_prefix(NAMESPACE).unwrap_or(property) {
            LABEL => value.value().clone_into(&mut self.label),
            "statePhase" => self.phase = Some(value.value().to_owned()),
            "statePhaseOrder" => self.order = value.value().parse().ok(),
            _ => {},
        }
    }

    /// The badge, which names the phase that its colour stands for.
    fn html(&self) -> String {
        let tone = self
            .phase
            .as_ref()
            .and(self.order)
            .filter(|order| *order < Self::TONES)
            .map(|order| format!(" title-phase-{}", order + 1))
            .unwrap_or_default();
        let phase = self
            .phase
            .as_ref()
            .map(|phase| {
                format!(
                    " <span class=\"title-phase\">{} phase</span>",
                    esc(phase)
                )
            })
            .unwrap_or_default();
        format!(
            "<p class=\"title-badge title-state{tone}\">{}{phase}</p>",
            esc(&self.label)
        )
    }
}

/// The parts of one thing.
struct Rail {
    label:   String,
    /// The entries in order, by IRI.
    entries: Vec<(String, Entry)>, // bounded: MAX_ENTRIES.
    /// The first states the thing is in, by label.
    states:  Vec<State>, // bounded: MAX_STATES, once all are read.
    /// How many others it is in.
    more:    usize,
}

/// What one page shows of a rail.
struct Place {
    rail:    String,
    current: Option<String>,
    badge:   Option<String>,
}

/// The rails of a website, read once: every page of a thing shows the same.
#[derive(Default)]
pub(super) struct Rails {
    // bounded: one per thing with pages, each with MAX_ENTRIES at most.
    rails: BTreeMap<String, Rail>,
    // bounded: the selected website page budget.
    pages: BTreeMap<String, Place>,
}

impl Rails {
    pub(super) async fn read(plan: &Plan) -> Result<Self> {
        let mut rails = Self::default();
        let mut current = Chapters::values(plan, "currentRailEntry").await?;
        let mut badges = Chapters::values(plan, "titleBadge").await?;
        for (page, rail) in Chapters::values(plan, "pageRail").await? {
            let current = current.remove(&page);
            let badge = badges.remove(&page);
            rails.pages.insert(page, Place { rail, current, badge });
        }
        if rails.pages.is_empty() {
            return Ok(rails);
        }
        let mut entries: BTreeMap<String, Entry> = BTreeMap::new(); // bounded: see `Rails::rails`.
        let mut rows = Self::statements(plan, "RailEntry").await?;
        while let Some(row) = rows.next().await? {
            if let (Term::NamedNode(entry), Term::NamedNode(property)) =
                (&row["subject"], &row["property"])
            {
                entries
                    .entry(entry.as_str().to_owned())
                    .or_default()
                    .state(property.as_str(), &row["value"]);
            }
        }
        let mut states: BTreeMap<String, State> = BTreeMap::new(); // bounded: the states of the lifecycles.
        let mut rows = Self::statements(plan, "ThingState").await?;
        while let Some(row) = rows.next().await? {
            if let (Term::NamedNode(state), Term::NamedNode(property)) =
                (&row["subject"], &row["property"])
            {
                states
                    .entry(state.as_str().to_owned())
                    .or_default()
                    .state(property.as_str(), &row["value"]);
            }
        }
        let mut rows = Self::statements(plan, "PageRail").await?;
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(iri), Term::NamedNode(property)) =
                (&row["subject"], &row["property"])
            else {
                continue
            };
            let rail = rails
                .rails
                .entry(iri.as_str().to_owned())
                .or_insert_with(|| {
                    Rail {
                        label:   String::new(),
                        entries: Vec::new(),
                        states:  Vec::new(),
                        more:    0,
                    }
                });
            match &row["value"] {
                Term::Literal(more) if *property == term("moreRailStates") => {
                    rail.more += more.value().parse::<usize>().unwrap_or(0);
                },
                Term::Literal(label) if property.as_str() == LABEL => {
                    label.value().clone_into(&mut rail.label);
                },
                Term::NamedNode(entry) if *property == term("railEntry") => {
                    ensure!(
                        rail.entries.len() < MAX_ENTRIES,
                        "page rail {iri} has more than {MAX_ENTRIES} entries"
                    );
                    if let Some(found) = entries.remove(entry.as_str()) {
                        rail.entries.push((entry.as_str().to_owned(), found));
                    }
                },
                Term::NamedNode(state) if *property == term("railState") => {
                    rail.states.extend(states.get(state.as_str()).cloned());
                },
                _ => {},
            }
        }
        for (iri, rail) in &mut rails.rails {
            ensure!(
                !rail.label.is_empty() &&
                    rail.entries.iter().all(|(_, e)| !e.label.is_empty()),
                "page rail {iri} or one of its entries has no label"
            );
            rail.states
                .sort_by(|left, right| left.label.cmp(&right.label));
            rail.more += rail.states.len().saturating_sub(MAX_STATES);
            rail.states.truncate(MAX_STATES);
            rail.entries.sort_by(|(_, left), (_, right)| {
                (left.order, &left.label).cmp(&(right.order, &right.label))
            });
        }
        Ok(rails)
    }

    /// Everything stated about the instances of `class`.
    async fn statements(plan: &Plan, class: &str) -> Result<Rows> {
        plan.dataset
            .select(format!(
                "SELECT DISTINCT ?subject ?property ?value WHERE {{ {} }}",
                plan.source.pattern(
                    &format!("?subject a {} ; ?property ?value", term(class)),
                    0
                )
            ))
            .await
    }

    /// The rail `page` shows, or `None`.
    pub(super) fn of(&self, page: &NamedNode) -> Option<PageRail<'_>> {
        let place = self.pages.get(page.as_str())?;
        Some(PageRail { rail: self.rails.get(&place.rail)?, place })
    }

    /// Whether `page` shows a part of a thing that has another page first.
    pub(super) fn is_part(&self, page: &NamedNode) -> bool {
        self.of(page).is_some_and(|shown| {
            shown.rail.entries.first().is_some_and(|(_, first)| {
                first.page.as_deref() != Some(page.as_str())
            })
        })
    }
}

/// The rail of one page.
pub(super) struct PageRail<'a> {
    rail:  &'a Rail,
    place: &'a Place,
}

impl PageRail<'_> {
    /// The page's `content`, with the rail beside its sections: the title
    /// and introduction, before the first section heading, stay above it.
    pub(super) fn around(
        &self,
        content: &str,
        page: &Page,
        headings: &[Heading],
        catalog: &Catalog,
    ) -> String {
        let (lead, sections) =
            content.split_at(content.find("<h2").unwrap_or(content.len()));
        let mut badges = String::new();
        if let Some(badge) = &self.place.badge {
            badges = format!("<p class=\"title-badge\">{}</p>", esc(badge));
        }
        badges.extend(self.rail.states.iter().map(State::html));
        if self.rail.more > 0 {
            badges.push_str(&format!(
                "<p class=\"title-badge title-state\">and {} more</p>",
                self.rail.more
            ));
        }
        let lead = lead.replacen("</h1>", &format!("</h1>{badges}"), 1);
        format!(
            "{lead}<div class=\"railed\"><div class=\"railed-frame\">{}<div \
             class=\"railed-content\">{sections}</div></div></\
             div><script>{SCRIPT}</script>",
            self.html(page, headings, catalog)
        )
    }

    fn html(
        &self,
        page: &Page,
        headings: &[Heading],
        catalog: &Catalog,
    ) -> String {
        let prefix = "../".repeat(page.route.matches('/').count());
        let mut items = String::new();
        for (iri, entry) in &self.rail.entries {
            let mut text = format!(
                "<span class=\"rail-label\">{}</span>",
                esc(&entry.label)
            );
            if let Some(value) = entry.note.as_ref().or(entry.count.as_ref()) {
                text.push_str(&format!(
                    " <span class=\"rail-value\">{}</span>",
                    esc(value)
                ));
            }
            let is_current = self.place.current.as_ref() == Some(iri);
            let route = entry
                .page
                .as_ref()
                .and_then(|id| catalog.pages.get(id))
                .map(|page| page.route.as_str());
            let here = route == Some(page.route.as_str());
            // A page beneath an entry's own page is in that entry, but is
            // not the page the entry links to.
            let current = match (is_current, here) {
                (true, true) => " aria-current=\"page\"",
                (true, false) => " aria-current=\"true\"",
                (false, _) => "",
            };
            // Another part that this page shows is one of its sections.
            let href = if here && !is_current {
                headings
                    .iter()
                    .find(|heading| {
                        heading.level == 2 && heading.title == entry.label
                    })
                    .map(|heading| format!("#{}", heading.anchor))
            } else {
                route.map(|route| format!("{prefix}{route}"))
            };
            items.push_str(&match href {
                Some(href) => {
                    format!(
                        "<li><a href=\"{}\"{current}>{text}</a></li>",
                        esc(&href)
                    )
                },
                None => format!("<li><span{current}>{text}</span></li>"),
            });
        }
        format!(
            "<nav class=\"page-rail\" aria-label=\"{}\"><ul>{items}</ul></nav>",
            esc(&self.rail.label)
        )
    }
}
