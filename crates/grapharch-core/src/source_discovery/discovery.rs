//! Bounded filesystem discovery with source-owned project exclusions.
use {
    super::exclusions::SourceExclusions,
    crate::{
        repository::resources::Document,
        source_format,
        source_walk::{SourceSelection, SourceWalk},
        view::RevisionView,
    },
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::path::{Component, Path, PathBuf},
};

pub async fn content_root(
    root: &Path,
    view: &RevisionView,
    project: &NamedNode,
) -> Result<PathBuf> {
    let Some(value) = view.optional(project, "contentSource").await? else {
        return Ok(root.to_owned());
    };
    let Term::Literal(value) = value else {
        anyhow::bail!("contentSource must be a relative directory path literal")
    };
    directory(root, value.value()).await
}

pub async fn include_roots(
    root: &Path,
    view: &RevisionView,
    project: &NamedNode,
) -> Result<Vec<PathBuf>> {
    let mut roots = Vec::new(); // bounded: eight explicitly configured include roots.
    let mut values = view.objects(project, "includeRoot").await?;
    while let Some(row) = values.next().await? {
        ensure!(
            roots.len() < 8,
            "includeRoot exceeds eight-directory budget"
        );
        let Term::Literal(value) = &row["value"] else {
            anyhow::bail!(
                "includeRoot must be a relative directory path literal"
            )
        };
        roots.push(directory(root, value.value()).await?);
    }
    roots.sort();
    roots.dedup();
    Ok(roots)
}

pub async fn directory(root: &Path, value: &str) -> Result<PathBuf> {
    let relative = Path::new(value);
    ensure!(
        !value.is_empty() &&
            value.len() <= 2048 &&
            relative.components().all(|part| {
                matches!(part, Component::Normal(_) | Component::CurDir)
            }),
        "source directory must be relative without traversal"
    );
    let directory = async_fs_io::canonicalize(root.join(relative)).await?;
    ensure!(
        directory.starts_with(root) &&
            async_fs_io::metadata(&directory).await?.is_dir(),
        "source directory must be inside project root"
    );
    Ok(directory)
}

pub async fn exclusions(
    root: &Path,
    view: &RevisionView,
    project: &NamedNode,
) -> Result<SourceExclusions> {
    SourceExclusions::read(root, view, project).await
}

pub async fn discover(
    root: &Path,
    view: &RevisionView,
    project: &NamedNode,
) -> Result<SourceSelection> {
    let base = root.to_owned();
    SourceWalk::new(root, move |path| {
        website_source(path) ||
            path.strip_prefix(&base).is_ok_and(plain_license)
    })
    .configured(view, project)
    .await?
    .select()
    .await
}

/// Whether the file at `relative`, a path below the content root, is a
/// license that only its name makes a page, such as `LICENSE`. One with an
/// extension is a page or a text file already.
pub fn plain_license(relative: &Path) -> bool {
    !website_source(relative) &&
        matches!(Document::at(relative), Some(Document::License))
}

/// Whether a website has a page, an image or a download of the file at `path`.
pub fn website_source(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == "CNAME") ||
        path.extension().is_some_and(|ext| {
            matches!(ext.to_str(), Some("md" | "mdx" | "ttl" | "txt"))
        }) ||
        source_format::image_mime(path).is_ok() ||
        source_format::is_pdf(path)
}
