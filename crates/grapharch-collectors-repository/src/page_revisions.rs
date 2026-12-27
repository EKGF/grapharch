//! The newest and the oldest commit that changed each collected page source:
//! the dates and author behind "Last update" and "Created"
//! (git-revision-date-localized parity).
//!
//! One bounded walk over first-parent history from HEAD finds the sources that
//! each commit changed; the newest change is the first seen and the creation
//! the last. Memory is a map bounded by the number of collected
//! sources. Sources outside a Git work tree get no record.
mod history;
#[cfg(test)]
mod tests;

use {
    anyhow::{Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::{Dataset, identity},
        namespace::{RDF_TYPE, term},
        rfc3339::Rfc3339,
        source_file::SourceRoot,
        view::RevisionView,
        writer::ContributionStream,
    },
    jiff::Timestamp,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::{collections::BTreeMap, path::PathBuf, sync::Arc},
};

/// Most page sources dated per build.
const MAX_SOURCES: usize =
    grapharch_core::family_limits::DISCOVERED_SOURCES as usize;
const PROCESSOR: &str = "urn:grapharch:page-revisions";

/// The newest change of one source.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PageRevision {
    date:    Timestamp,
    author:  String,
    /// The date of the oldest commit that changed the source.
    created: Timestamp,
}

/// Dates for the page sources of `project` that `root` holds, as one
/// collector.
pub async fn collectors(
    dataset: &Dataset,
    project: &str,
    root: &SourceRoot,
) -> Result<Vec<Arc<dyn Collector>>> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_collected_for(project).await?,
    );
    // Pages by their source path, data distributions by theirs.
    let pattern = |path: &str, index| {
        view.pattern(
            &format!(
                "?fragment {} ?path ; {} ?contribution . ?contribution {} \
                 ?file",
                term(path),
                term("contribution"),
                term("source")
            ),
            index,
        )
    };
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?path ?file WHERE {{ {{ {} }} UNION {{ {} }} }}",
            pattern("sourcePath", 0),
            pattern("distributionPath", 1)
        ))
        .await?;
    let mut by_repository: BTreeMap<PathBuf, Vec<(String, String)>> =
        BTreeMap::new(); // bounded: MAX_SOURCES.
    let mut count = 0;
    while let Some(row) = rows.next().await? {
        let (Term::Literal(path), Term::Literal(file)) =
            (&row["path"], &row["file"])
        else {
            continue;
        };
        // A source of a pinned commit has an identity, not a file.
        if file.value().starts_with("urn:") {
            continue;
        }
        let file = root.directory().join(file.value());
        let Some(root) = file.ancestors().find(|dir| dir.join(".git").exists())
        else {
            continue;
        };
        let Ok(relative) = file.strip_prefix(root) else {
            continue
        };
        count += 1;
        ensure!(
            count <= MAX_SOURCES,
            "page revisions exceed {MAX_SOURCES} sources"
        );
        by_repository.entry(root.to_owned()).or_default().push((
            path.value().to_owned(),
            relative.to_string_lossy().replace('\\', "/"),
        ));
    }
    if by_repository.is_empty() {
        return Ok(Vec::new());
    }
    let project = NamedNode::new(project)?;
    let revisions = tokio::task::spawn_blocking(
        move || -> Result<Vec<(String, PageRevision)>> {
            let mut dated = Vec::new(); // bounded: MAX_SOURCES.
            for (root, sources) in by_repository {
                let paths: Vec<String> =
                    sources.iter().map(|(_, repo)| repo.clone()).collect();
                let found = history::changes(&root, &paths)?;
                for (page, repo) in sources {
                    if let Some(revision) = found.get(&repo) {
                        dated.push((page, revision.clone()));
                    }
                }
            }
            dated.sort_by(|a, b| a.0.cmp(&b.0));
            Ok(dated)
        },
    )
    .await??;
    Ok(vec![Arc::new(PageRevisions {
        project,
        revisions,
    })])
}

/// The page revisions of one build.
struct PageRevisions {
    project:   NamedNode,
    revisions: Vec<(String, PageRevision)>, // bounded: MAX_SOURCES.
}

impl PageRevisions {
    /// The record of the page whose source path is `path`.
    fn node(project: &NamedNode, path: &str) -> NamedNode {
        identity("page-revision", &[project.as_str(), path])
    }
}

#[async_trait]
impl Collector for PageRevisions {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    self.project.as_str(),
            describes: Described::Project,
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let mut digest = String::new();
        for (path, revision) in &self.revisions {
            let node = Self::node(&self.project, path);
            for (predicate, object) in [
                (
                    NamedNode::new_unchecked(RDF_TYPE),
                    Term::from(term("PageRevision")),
                ),
                (
                    term("sourcePath"),
                    Literal::new_simple_literal(path).into(),
                ),
                (
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/created",
                    ),
                    Literal::new_typed_literal(
                        revision.created.to_rfc3339(),
                        NamedNode::new_unchecked(
                            "http://www.w3.org/2001/XMLSchema#dateTime",
                        ),
                    )
                    .into(),
                ),
                (
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/modified",
                    ),
                    Literal::new_typed_literal(
                        revision.date.to_rfc3339(),
                        NamedNode::new_unchecked(
                            "http://www.w3.org/2001/XMLSchema#dateTime",
                        ),
                    )
                    .into(),
                ),
                (
                    NamedNode::new_unchecked("https://schema.org/author"),
                    Literal::new_simple_literal(&revision.author).into(),
                ),
            ] {
                stream
                    .write(Quad::new(
                        node.clone(),
                        predicate,
                        object,
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
            digest.push_str(&format!(
                "{path}={}/{};",
                revision.date.as_second(),
                revision.created.as_second()
            ));
        }
        Ok(format!(
            "page-revisions-v2:{}",
            hex::encode(<sha2::Sha256 as sha2::Digest>::digest(
                digest.as_bytes()
            ))
        ))
    }
}
