//! Printed contents of Rust reference pages in a website companion PDF.
use {
    super::model::Plan,
    anyhow::{Result, bail, ensure},
    grapharch_core::{CODE_MAX_PAGES as MAX_PAGES, namespace::term},
    oxrdf::{NamedNode, Term},
    std::collections::{HashMap, HashSet},
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Contents {
    #[default]
    All,
    PlacementOnly,
    None,
}

#[derive(Default)]
pub struct CompanionContents {
    // bounded: the code documentor also limits generated pages to MAX_PAGES.
    rust_pages: HashMap<NamedNode, Contents>,
}

impl CompanionContents {
    pub async fn read(plan: &Plan) -> Result<Self> {
        let pages = plan.source.pattern(
            &format!(
                "?page a {} ; {} ?item",
                term("CodeReferencePage"),
                term("subject"),
            ),
            0,
        );
        let rust = plan.source.pattern("?item a ?class", 1);
        let packages = plan.source.pattern(
            &format!("?package {} ?manifest", term("manifestPath")),
            2,
        );
        let shallow = plan.source.pattern(
            &format!(
                "?package {module} ?root . ?root {module}? ?item",
                module = term("rustModule"),
            ),
            3,
        );
        let loose = plan.source.pattern(
            &format!(
                "{} {module} ?root . ?root {module}? ?item",
                plan.project,
                module = term("rustModule"),
            ),
            0,
        );
        // bounded: the crate roots and their direct modules, at most
        // MAX_PAGES of the code documentor's items.
        let mut placed = HashSet::new();
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?item WHERE {{ {{ {packages} {shallow} }} \
                 UNION {{ {loose} }} }}"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            placed.insert(row["item"].clone());
        }
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?page ?item WHERE {{ VALUES ?class {{ {} {} \
                 }} {pages} {rust} }}",
                term("RustModule"),
                term("RustDeclaration"),
            ))
            .await?;
        let mut rust_pages = HashMap::new();
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(page) = &row["page"] else {
                bail!("invalid Rust reference page contents classification");
            };
            let contents = if placed.contains(&row["item"]) {
                Contents::PlacementOnly
            } else {
                Contents::None
            };
            ensure!(
                rust_pages.len() < MAX_PAGES,
                "Rust reference page index exceeds budget"
            );
            ensure!(
                rust_pages
                    .insert(page.clone(), contents)
                    .is_none_or(|previous| previous == contents),
                "ambiguous Rust reference page classification: {page}"
            );
        }
        Ok(Self { rust_pages })
    }

    pub fn for_page(&self, page: &NamedNode) -> Contents {
        self.rust_pages.get(page).copied().unwrap_or_default()
    }
}
