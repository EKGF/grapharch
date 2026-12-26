//! Retained authored fragments can be composed into a differently routed page,
//! and a file can be a copy of the page that has its address.
use {
    super::{Catalog, Plan, node},
    anyhow::{Result, bail, ensure},
    grapharch_core::namespace::term,
    oxrdf::{NamedNode, Term},
};
pub(super) fn retain(
    catalog: &mut Catalog,
    fragment: &NamedNode,
    owner: &NamedNode,
    paths: Vec<Term>,
) -> Result<()> {
    if fragment == owner {
        return Ok(());
    }
    for value in paths {
        let Term::Literal(path) = value else {
            anyhow::bail!("fragment source path must be literal")
        };
        let path = path.value();
        ensure!(
            path.len() <= 4096 &&
                !path.starts_with('/') &&
                path.split('/').all(|part| !matches!(part, "" | "." | "..")),
            "invalid composed fragment source path"
        );
        ensure!(
            catalog.sources.len() <
                grapharch_core::family_limits::LINK_INDEX_ENTRIES,
            "website source aliases exceed budget"
        );
        if let Some(previous) =
            catalog.sources.insert(path.into(), owner.as_str().into())
        {
            ensure!(
                previous == owner.as_str(),
                "ambiguous composed source alias: {path}"
            );
        }
    }
    Ok(())
}

/// Index the published pages by the files that are copies of them.
pub(super) async fn copies(plan: &Plan, catalog: &mut Catalog) -> Result<()> {
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT DISTINCT ?page ?path WHERE {{ {} }} ORDER BY ?path ?page",
            plan.source.pattern(
                &format!("?page {} ?path", term("copySourcePath")),
                0
            )
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        let page = node(&row["page"])?;
        let Term::Literal(path) = &row["path"] else {
            bail!("the source path of a copy must be a literal")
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
            .entry(path.value().to_owned())
            .or_insert_with(|| page.as_str().into());
    }
    Ok(())
}
