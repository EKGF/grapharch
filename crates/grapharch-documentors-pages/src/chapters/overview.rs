//! The sections of one chapter that have pages, as landing page rows.
use {
    anyhow::{Result, ensure},
    grapharch_core::{
        chapter::{
            Chapter,
            ChapterCatalogue,
            ChapterInventory,
            ChapterSection,
            SpecifiedPages,
        },
        view::RevisionView,
    },
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt::Write,
    },
};

/// One section with pages: its index page and how many entries it lists.
pub(super) struct Row<'a> {
    section: &'a ChapterSection,
    index:   NamedNode,
    route:   String,
    entries: usize,
    /// The entries its index lists, when that differs from its pages: a
    /// catalogue that also links files whose page is elsewhere.
    listed:  Option<u64>,
}

/// The rows of one chapter's landing page, in section order.
pub(super) struct Overview<'a> {
    pub(super) chapter: &'a Chapter,
    // bounded: the catalogue's sections of one chapter.
    rows:               Vec<Row<'a>>,
}

impl<'a> Overview<'a> {
    /// Every chapter with at least one section that has pages.
    pub(super) async fn read(
        view: &RevisionView,
        catalogue: &'a ChapterCatalogue,
        inventory: &ChapterInventory,
    ) -> Result<Vec<Self>> {
        // bounded: one entry per declared section.
        let mut indexes: BTreeMap<&NamedNode, NamedNode> = BTreeMap::new();
        let mut counts: BTreeMap<&NamedNode, usize> = BTreeMap::new();
        // A page that a specification documents is no entry of its section,
        // and a section with only such pages has no row: the Specs chapter
        // lists them.
        let specified = SpecifiedPages::read(view).await?;
        let mut covered: BTreeSet<&NamedNode> = BTreeSet::new();
        for (page, membership) in inventory.iter() {
            let Some(section) = &membership.section else {
                continue
            };
            let key = catalogue
                .section(section)
                .expect("inventory sections are declared")
                .iri
                .as_named_node();
            if membership.index {
                ensure!(
                    indexes.insert(key, page.clone()).is_none(),
                    "section {section} has more than one ga:SectionIndexPage"
                );
            }
            if membership.counted() {
                if specified.replaces(page, membership) {
                    covered.insert(key);
                } else {
                    *counts.entry(key).or_default() += 1;
                }
            }
        }
        // A chapter one of whose own section pages is its landing page,
        // as a website's own chapter can declare, has no generated one.
        let landed: Vec<_> = inventory
            .iter()
            .filter(|(_, membership)| {
                membership.landing && membership.section.is_some()
            })
            .map(|(_, membership)| membership.chapter.clone())
            .collect(); // bounded: one per declared chapter.
        let mut overviews = Vec::new(); // bounded: declared chapters.
        for chapter in catalogue
            .chapters()
            .iter()
            .filter(|chapter| !landed.contains(&chapter.iri))
        {
            let mut rows = Vec::new();
            for section in catalogue.sections_of(&chapter.iri) {
                let key = section.iri.as_named_node();
                let Some(index) = indexes.get(key) else {
                    ensure!(
                        !counts.contains_key(key),
                        "section {} has pages but no ga:SectionIndexPage",
                        section.iri
                    );
                    continue
                };
                if covered.contains(key) && !counts.contains_key(key) {
                    continue;
                }
                let listed = match view.optional(index, "listedEntries").await?
                {
                    Some(oxrdf::Term::Literal(n)) => Some(n.value().parse()?),
                    None => None,
                    Some(other) => {
                        anyhow::bail!(
                            "ga:listedEntries must be a number, not {other}"
                        )
                    },
                };
                rows.push(Row {
                    section,
                    route: view.text(index, "route").await?,
                    index: index.clone(),
                    entries: counts.get(key).copied().unwrap_or_default(),
                    listed,
                });
            }
            if !rows.is_empty() {
                overviews.push(Self { chapter, rows });
            }
        }
        Ok(overviews)
    }

    /// The index pages this landing page heads.
    pub(super) fn indexes(&self) -> impl Iterator<Item = &NamedNode> {
        self.rows.iter().map(|row| &row.index)
    }

    pub(super) fn markdown(&self) -> Result<String> {
        let mut body = String::new();
        if let Some(description) = &self.chapter.description {
            writeln!(body, "{}\n", cell(description))?;
        }
        body.push_str(
            "| ChapterSection | Entries | About |\n| --- | ---: | --- |\n",
        );
        for row in &self.rows {
            writeln!(
                body,
                "| [{}]({}) | {} | {} |",
                cell(&row.section.label),
                self.chapter.route.link_to(&row.route),
                row.count(),
                row.section
                    .description
                    .as_deref()
                    .map(cell)
                    .unwrap_or_default()
            )?;
        }
        Ok(body)
    }
}

impl Row<'_> {
    /// The entries column: the pages, or every listed entry and how many of
    /// them have a page in this section. A section whose lists have pages of
    /// their own as well counts only what they list.
    fn count(&self) -> String {
        match self.listed {
            Some(listed) if listed > self.entries as u64 => {
                format!("{listed} ({} with their own page)", self.entries)
            },
            Some(listed) => listed.to_string(),
            None => self.entries.to_string(),
        }
    }
}

/// Text safe inside a Markdown table cell or paragraph.
fn cell(text: &str) -> String {
    grapharch_core::plain_text::PlainText::new(text).cell()
}
