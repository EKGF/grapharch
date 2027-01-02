//! Folders as navigation groups: in a zero-configuration build, a page in a
//! folder whose README or index page exists becomes a child of that page, so
//! the folder is a real grouping of the sidebar. Pages that already name a
//! parent keep it, and a repository-root page is never a parent.
use {
    anyhow::Result,
    grapharch_core::{
        AUTHORED_MAX_PAGES,
        OTHER_MAX_PAGES,
        dataset::{Dataset, Stage},
        namespace::term,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentor_support::quads::quad,
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

const PROCESSOR: &str = "urn:grapharch:quick-folder-groups";
/// Most pages grouped: every authored page, and the generated pages that a
/// source file has.
const MAX_PAGES: usize = AUTHORED_MAX_PAGES + OTHER_MAX_PAGES;

/// The folder of a source path, and whether the path is its index page.
fn folder(path: &str) -> (&str, bool) {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    (
        folder,
        stem.eq_ignore_ascii_case("readme") ||
            stem.eq_ignore_ascii_case("index"),
    )
}

pub(super) async fn bind(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &NamedNode,
) -> Result<()> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project.as_str()).await?,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT ?page ?path ?parent WHERE {{ {} OPTIONAL {{ {} }} FILTER \
             NOT EXISTS {{ {} }} }} ORDER BY ?path",
            view.pattern(
                &format!(
                    "?page a {} ; {} ?path",
                    term("Page"),
                    term("sourcePath")
                ),
                0
            ),
            view.pattern(
                &format!("?page {} ?parent", term("parentTopic")),
                1
            ),
            view.pattern(&format!("?page {} ?section", term("section")), 2),
        ))
        .await?;
    // bounded: MAX_PAGES pages.
    let mut pages: Vec<(NamedNode, String, bool)> = Vec::new();
    let mut indexes: BTreeMap<String, NamedNode> = BTreeMap::new();
    while let Some(row) = rows.next().await? {
        let (Term::NamedNode(page), Term::Literal(path)) =
            (&row["page"], &row["path"])
        else {
            continue;
        };
        // The website has no room for the others, which are reported when
        // its pages are placed.
        if pages.len() >= MAX_PAGES {
            break;
        }
        let (folder, index) = folder(path.value());
        if index && !folder.is_empty() {
            indexes.insert(folder.to_owned(), page.clone());
        }
        pages.push((
            page.clone(),
            path.value().to_owned(),
            row.get("parent").is_some(),
        ));
    }
    let mut stream = writer
        .begin_stage(
            project.as_str(),
            PROCESSOR,
            project.as_str(),
            &view_revision(&pages),
            Stage::Document,
        )
        .await?;
    let result: Result<()> = async {
        for (page, path, parented) in &pages {
            if *parented || grapharch_collectors_markdown::adr::recognizes(path)
            {
                continue;
            }
            let (own, index) = folder(path);
            // An index page joins its enclosing folder's group; any other
            // page joins its own folder's.
            let mut candidate = if index {
                own.rsplit_once('/').map(|(up, _)| up)
            } else {
                Some(own)
            };
            while let Some(folder) =
                candidate.filter(|folder| !folder.is_empty())
            {
                if let Some(parent) =
                    indexes.get(folder).filter(|parent| *parent != page)
                {
                    stream
                        .write(quad(page, "parentTopic", parent.clone()))
                        .await?;
                    break;
                }
                candidate = folder.rsplit_once('/').map(|(up, _)| up);
            }
        }
        Ok(())
    }
    .await;
    if let Err(error) = result {
        stream.abort().await?;
        return Err(error);
    }
    stream.complete().await
}

fn view_revision(pages: &[(NamedNode, String, bool)]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for (page, path, parented) in pages {
        hash.update(page.as_str().as_bytes());
        hash.update(path.as_bytes());
        hash.update([u8::from(*parented)]);
    }
    format!(
        "quick-folder-groups-v1:{}",
        hex::encode(hash.finalize())
    )
}
