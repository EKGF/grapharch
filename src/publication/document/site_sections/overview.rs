//! The subsections of one section that have pages, as landing page rows.
use {
    crate::publication::{
        site_section::{
            Section,
            SectionCatalogue,
            SectionInventory,
            Subsection,
        },
        view::RevisionView,
    },
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    std::{collections::BTreeMap, fmt::Write},
};

/// One subsection with pages: its index page and how many entries it lists.
pub(super) struct Row<'a> {
    subsection: &'a Subsection,
    index:      NamedNode,
    route:      String,
    entries:    usize,
    /// The entries its index lists, when that differs from its pages: a
    /// catalogue that also links files whose page is elsewhere.
    listed:     Option<u64>,
}

/// The rows of one section's landing page, in subsection order.
pub(super) struct Overview<'a> {
    pub(super) section: &'a Section,
    // bounded: the catalogue's subsections of one section.
    rows:               Vec<Row<'a>>,
}

impl<'a> Overview<'a> {
    /// Every section with at least one subsection that has pages.
    pub(super) async fn read(
        view: &RevisionView,
        catalogue: &'a SectionCatalogue,
        inventory: &SectionInventory,
    ) -> Result<Vec<Self>> {
        // bounded: one entry per declared subsection.
        let mut indexes: BTreeMap<&NamedNode, NamedNode> = BTreeMap::new();
        let mut counts: BTreeMap<&NamedNode, usize> = BTreeMap::new();
        for (page, membership) in inventory.iter() {
            let Some(subsection) = &membership.subsection else {
                continue
            };
            let key = catalogue
                .subsection(subsection)
                .expect("inventory subsections are declared")
                .iri
                .as_named_node();
            if membership.index {
                ensure!(
                    indexes.insert(key, page.clone()).is_none(),
                    "website subsection {subsection} has more than one \
                     ga:SubsectionIndexPage"
                );
            }
            if membership.counted() {
                *counts.entry(key).or_default() += 1;
            }
        }
        let mut overviews = Vec::new(); // bounded: declared sections.
        for section in catalogue.sections() {
            let mut rows = Vec::new();
            for subsection in catalogue.subsections_of(&section.iri) {
                let key = subsection.iri.as_named_node();
                let Some(index) = indexes.get(key) else {
                    ensure!(
                        !counts.contains_key(key),
                        "website subsection {} has pages but no \
                         ga:SubsectionIndexPage",
                        subsection.iri
                    );
                    continue
                };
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
                    subsection,
                    route: view.text(index, "route").await?,
                    index: index.clone(),
                    entries: counts.get(key).copied().unwrap_or_default(),
                    listed,
                });
            }
            if !rows.is_empty() {
                overviews.push(Self { section, rows });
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
        if let Some(description) = &self.section.description {
            writeln!(body, "{}\n", cell(description))?;
        }
        body.push_str(
            "| Subsection | Entries | About |\n| --- | ---: | --- |\n",
        );
        for row in &self.rows {
            writeln!(
                body,
                "| [{}]({}) | {} | {} |",
                cell(&row.subsection.label),
                self.section.route.link_to(&row.route),
                row.count(),
                row.subsection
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
    /// them have a page in this subsection.
    fn count(&self) -> String {
        match self.listed {
            Some(listed) if listed != self.entries as u64 => {
                format!("{listed} ({} with their own page)", self.entries)
            },
            _ => self.entries.to_string(),
        }
    }
}

/// Text safe inside a Markdown table cell or paragraph.
fn cell(text: &str) -> String {
    crate::publication::document::plain_text::PlainText::new(text).cell()
}
