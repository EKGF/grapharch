//! The pages whose subject a published specification documents.
use {
    super::Membership,
    crate::{namespace::term, view::RevisionView},
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeSet,
};

/// Most pages that may link a specification in one revision.
const MAX_PAGES: usize = 65_536;

/// The pages with a `ga:specificationRoute`: each is the home of an
/// ontology whose specification the Specs chapter lists. The specification
/// documents the ontology, so its section of Data does not list the page
/// again: the page keeps its address and its content, and is no entry of
/// the sidebar or of the chapter's landing page. A vendored copy stays
/// listed: that it is a copy of an external vocabulary is what Data says
/// of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpecifiedPages {
    // bounded: MAX_PAGES.
    pages: BTreeSet<NamedNode>,
}

impl SpecifiedPages {
    /// Read the pages of the revision that `view` pins.
    pub async fn read(view: &RevisionView) -> Result<Self> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?page WHERE {{ {} }} ORDER BY ?page",
                view.pattern(
                    &format!("?page {} ?route", term("specificationRoute")),
                    0
                ),
            ))
            .await?;
        let mut pages = BTreeSet::new();
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(page) = &row["page"] else {
                continue
            };
            ensure!(
                pages.len() < MAX_PAGES,
                "more than {MAX_PAGES} pages link a specification"
            );
            pages.insert(page.clone());
        }
        Ok(Self { pages })
    }

    /// Whether the Specs chapter lists the subject of `page` in place of
    /// the section that `membership` puts the page in.
    pub fn replaces(&self, page: &NamedNode, membership: &Membership) -> bool {
        membership.section.as_ref().is_some_and(|section| {
            *section.as_named_node() != term("VendoredOntologiesSection")
        }) && !membership.index &&
            self.pages.contains(page)
    }
}
