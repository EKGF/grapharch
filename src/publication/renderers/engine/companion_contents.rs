//! Printed contents of Rust reference pages in a website companion PDF.
use {
    super::model::Plan,
    crate::publication::core::{CODE_MAX_PAGES as MAX_PAGES, namespace::term},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::HashMap,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::publication::renderers) enum Contents {
    #[default]
    All,
    PlacementOnly,
    None,
}

#[derive(Default)]
pub(in crate::publication::renderers) struct CompanionContents {
    // bounded: the code documentor also limits generated pages to MAX_PAGES.
    rust_pages: HashMap<NamedNode, Contents>,
}

impl CompanionContents {
    pub(in crate::publication::renderers) async fn read(
        plan: &Plan,
    ) -> Result<Self> {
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
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?page ?shallow WHERE {{
                VALUES ?class {{ {} {} }}
                {pages} {rust}
                BIND(EXISTS {{ {packages} {shallow} }} AS ?shallow)
            }}",
                term("RustModule"),
                term("RustDeclaration"),
            ))
            .await?;
        let mut rust_pages = HashMap::new();
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(page), Term::Literal(shallow)) =
                (&row["page"], &row["shallow"])
            else {
                bail!("invalid Rust reference page contents classification");
            };
            let contents = match shallow.value() {
                "true" => Contents::PlacementOnly,
                "false" => Contents::None,
                _ => {
                    bail!("Rust reference page classification must be boolean")
                },
            };
            ensure!(
                rust_pages.len() < MAX_PAGES,
                "Rust reference page index exceeds budget"
            );
            ensure!(
                rust_pages.insert(page.clone(), contents).is_none(),
                "ambiguous Rust reference page classification: {page}"
            );
        }
        Ok(Self { rust_pages })
    }

    pub(in crate::publication::renderers) fn for_page(
        &self,
        page: &NamedNode,
    ) -> Contents {
        self.rust_pages.get(page).copied().unwrap_or_default()
    }
}
