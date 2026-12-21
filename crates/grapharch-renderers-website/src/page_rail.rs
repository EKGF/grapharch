//! The rail of a page: the list of parts of the thing it is about, which
//! every page of that thing shows.
use {
    super::catalog::{Catalog, Page},
    anyhow::{Result, bail, ensure},
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::{NamedNode, Term},
    std::cmp::Ordering,
};

/// Most entries of one rail.
const MAX_ENTRIES: usize = 64;

/// The styles of rails, title badges and trees.
pub(super) const CSS: &str = include_str!("page_rail.css");

/// Brings the current entry of a scrolling rail or tree into view.
const SCRIPT: &str = include_str!("page_rail.js");

/// One entry of a rail.
struct Entry {
    order:   u32,
    label:   String,
    count:   Option<String>,
    note:    Option<String>,
    /// The website-relative route of the entry's page, when the website
    /// has one.
    route:   Option<String>,
    current: bool,
}

/// The `rdfs:label` of a rail or entry, which both must have.
async fn label(plan: &Plan, iri: &NamedNode) -> Result<String> {
    let property =
        NamedNode::new_unchecked("http://www.w3.org/2000/01/rdf-schema#label");
    match plan.source.optional_by(iri, &property).await? {
        Some(Term::Literal(label)) => Ok(label.value().to_owned()),
        _ => bail!("{iri} of a page rail has no label"),
    }
}

pub(super) struct PageRail {
    label:   String,
    badge:   Option<String>,
    entries: Vec<Entry>, // bounded: MAX_ENTRIES.
}

impl PageRail {
    /// The rail `page` shows, or `None`.
    pub(super) async fn read(
        plan: &Plan,
        page: &NamedNode,
        catalog: &Catalog,
    ) -> Result<Option<Self>> {
        let Some(Term::NamedNode(rail)) =
            plan.source.optional(page, "pageRail").await?
        else {
            return Ok(None);
        };
        let text = |term: Option<Term>| {
            match term {
                Some(Term::Literal(value)) => Some(value.value().to_owned()),
                _ => None,
            }
        };
        let current = plan.source.optional(page, "currentRailEntry").await?;
        let mut iris = Vec::new(); // bounded: MAX_ENTRIES.
        let mut rows = plan.source.objects(&rail, "railEntry").await?;
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(entry) = &row["value"] {
                iris.push(entry.clone());
            }
            ensure!(
                iris.len() <= MAX_ENTRIES,
                "page rail {rail} has more than {MAX_ENTRIES} entries"
            );
        }
        let mut entries = Vec::new(); // bounded: MAX_ENTRIES.
        for iri in iris {
            let target = plan.source.optional(&iri, "entryPage").await?;
            entries.push(Entry {
                order:   text(
                    plan.source.optional(&iri, "sectionOrder").await?,
                )
                .and_then(|order| order.parse().ok())
                .unwrap_or(u32::MAX),
                label:   label(plan, &iri).await?,
                count:   text(plan.source.optional(&iri, "entryCount").await?),
                note:    text(plan.source.optional(&iri, "entryNote").await?),
                route:   match target {
                    Some(Term::NamedNode(target)) => {
                        catalog
                            .pages
                            .get(target.as_str())
                            .map(|page| page.route.clone())
                    },
                    _ => None,
                },
                current: current == Some(Term::NamedNode(iri)),
            });
        }
        entries.sort_by(|left, right| {
            match left.order.cmp(&right.order) {
                Ordering::Equal => left.label.cmp(&right.label),
                order => order,
            }
        });
        Ok(Some(Self {
            label: label(plan, &rail).await?,
            badge: text(plan.source.optional(page, "titleBadge").await?),
            entries,
        }))
    }

    /// The page's `content`, with the rail beside its sections: the title
    /// and introduction, before the first section heading, stay above it.
    pub(super) fn around(&self, content: &str, page: &Page) -> String {
        let (lead, sections) =
            content.split_at(content.find("<h2").unwrap_or(content.len()));
        let lead = match &self.badge {
            Some(badge) => {
                lead.replacen(
                    "</h1>",
                    &format!(
                        "</h1><p class=\"title-badge\">{}</p>",
                        esc(badge)
                    ),
                    1,
                )
            },
            None => lead.to_owned(),
        };
        format!(
            "{lead}<div class=\"railed\"><div class=\"railed-frame\">{}<div \
             class=\"railed-content\">{sections}</div></div></\
             div><script>{SCRIPT}</script>",
            self.html(page)
        )
    }

    fn html(&self, page: &Page) -> String {
        let prefix = "../".repeat(page.route.matches('/').count());
        let mut items = String::new();
        for entry in &self.entries {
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
            // A page beneath an entry's own page is in that entry, but is
            // not the page the entry links to.
            let current = match (entry.current, &entry.route) {
                (true, Some(route)) if *route == page.route => {
                    " aria-current=\"page\""
                },
                (true, _) => " aria-current=\"true\"",
                (false, _) => "",
            };
            items.push_str(&match &entry.route {
                Some(route) => {
                    format!(
                        "<li><a href=\"{prefix}{}\"{current}>{text}</a></li>",
                        esc(route)
                    )
                },
                None => format!("<li><span{current}>{text}</span></li>"),
            });
        }
        format!(
            "<nav class=\"page-rail\" aria-label=\"{}\"><ul>{items}</ul></nav>",
            esc(&self.label)
        )
    }
}
