//! Resolve collected source-path menu hints to real page identities before
//! planning.
use {
    super::left_out_pages::LeftOutPages,
    anyhow::{Result, ensure},
    grapharch_core::{
        dataset::{Dataset, Stage},
        namespace::term,
        site_issue::{IssueRecorder, SiteIssue},
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::collections::{BTreeMap, BTreeSet},
};

pub(super) async fn bind(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    left_out: &LeftOutPages,
) -> Result<()> {
    let collected = dataset.snapshot_collected_for(project).await?;
    let view = RevisionView::new(dataset.clone(), collected.clone());
    let mut entries = dataset
        .select(format!(
            "SELECT DISTINCT ?entry ?path WHERE {{ {} }} ORDER BY ?entry",
            view.pattern(
                &format!(
                    "?entry a {} ; {} ?path",
                    term("NavigationEntry"),
                    term("sourcePath")
                ),
                0
            )
        ))
        .await?;
    let mut pending = Vec::new(); // bounded: three regions of 512 entries.
    while let Some(row) = entries.next().await? {
        ensure!(
            pending.len() < 1536,
            "navigation bindings exceed 1536 entries"
        );
        let (Term::NamedNode(entry), Term::Literal(path)) =
            (&row["entry"], &row["path"])
        else {
            anyhow::bail!(
                "navigation source path must be a literal on an identified \
                 entry"
            )
        };
        ensure!(
            view.optional(entry, "page").await?.is_none() &&
                view.optional(entry, "url").await?.is_none(),
            "navigation entry cannot combine sourcePath with page or URL"
        );
        pending.push((entry.clone(), path.value().to_owned()));
    }
    if pending.is_empty() {
        return Ok(());
    }
    let pages_view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project).await?,
    );
    let requested = pending
        .iter()
        .map(|(_, path)| path.as_str())
        .collect::<BTreeSet<_>>(); // bounded by the pending bindings.
    let values = requested
        .iter()
        .map(|path| Literal::new_simple_literal(*path).to_string())
        .collect::<Vec<_>>() // bounded by the distinct requested paths.
        .join(" ");
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?page ?path WHERE {{ VALUES ?path {{ {values} }} \
             {} }}",
            pages_view.pattern(
                &format!(
                    "?page a {} ; {} ?path",
                    term("Page"),
                    term("sourcePath")
                ),
                0
            )
        ))
        .await?;
    let mut pages = BTreeMap::new(); // bounded by the distinct requested paths.
    while let Some(row) = rows.next().await? {
        let (Term::NamedNode(page), Term::Literal(path)) =
            (&row["page"], &row["path"])
        else {
            anyhow::bail!("invalid page identity or source path")
        };
        ensure!(
            pages
                .insert(path.value().to_owned(), page.clone())
                .is_none(),
            "ambiguous navigation source path {}",
            path.value()
        );
    }
    let mut stream = writer
        .begin_stage(
            project,
            "urn:grapharch:website-navigation-bindings",
            project,
            collected.as_str(),
            Stage::Document,
        )
        .await?;
    let mut omitted = BTreeSet::new(); // bounded by the pending bindings.
    for (entry, path) in pending {
        let Some(page) = pages.get(&path) else {
            // The entry stays without a page, so no menu shows it.
            ensure!(
                left_out.contains(&path),
                "navigation source path has no collected page: {path}"
            );
            omitted.insert(path);
            continue;
        };
        stream
            .write(Quad::new(
                entry,
                term("page"),
                page.clone(),
                GraphName::DefaultGraph,
            ))
            .await?;
    }
    stream.complete().await?;
    let about = NamedNode::new(project)?;
    let issues: Vec<_> = omitted
        .into_iter()
        .map(|page| (SiteIssue::OmittedMenuPage { page }, about.clone()))
        .collect(); // bounded by the pending bindings.
    SiteIssue::record(
        IssueRecorder::Navigation,
        &issues,
        dataset,
        writer,
        project,
    )
    .await
}
