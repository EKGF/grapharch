//! A Markdown file that a use case or story claims has no page of its own:
//! a link to it leads to the page that shows it.
use {
    super::{Catalog, Plan, node},
    anyhow::{Result, bail, ensure},
    grapharch_core::{
        namespace::{RDF_TYPE, term},
        source_link::RepositoryPath,
    },
    oxrdf::Term,
};

/// Index the pages of use cases and stories by the Markdown files they show.
/// A file's path is relative to the source root, a page's to the project's
/// `ga:contentSource` beneath it; no page links to a file outside that.
pub(super) async fn read(plan: &Plan, catalog: &mut Catalog) -> Result<()> {
    let content =
        RepositoryPath::content_source(&plan.source, &plan.project).await?;
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT DISTINCT ?page ?path WHERE {{ VALUES ?class {{ {} {} }} \
             {} {} }} ORDER BY ?path ?page",
            term("UseCasePage"),
            term("StoryPage"),
            plan.source.pattern(
                &format!(
                    "?page <{RDF_TYPE}> ?class ; \
                     <http://purl.org/dc/terms/subject> ?owner"
                ),
                0
            ),
            plan.source.pattern(
                &format!(
                    "?owner {} ?file . ?file {} ?path ; {} ?text",
                    term("companionFile"),
                    term("distributionPath"),
                    term("documentText")
                ),
                1
            )
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        let page = node(&row["page"])?;
        let Term::Literal(path) = &row["path"] else {
            bail!("distribution path must be a literal")
        };
        let Some(path) = content.beneath(path.value()) else {
            continue;
        };
        if !catalog.pages.contains_key(page.as_str()) {
            continue;
        }
        ensure!(
            catalog.sources.len() <
                grapharch_core::family_limits::LINK_INDEX_ENTRIES,
            "website source aliases exceed budget"
        );
        catalog
            .sources
            .entry(path.to_owned())
            .or_insert_with(|| page.as_str().into());
    }
    Ok(())
}
