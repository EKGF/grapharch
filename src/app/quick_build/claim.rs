//! Recognizes the earlier output of the same sources.
//!
//! Before 0.3.38 the project of a website without definitions was named by a
//! hash of the remote as it was written, and of the source path.
use {
    anyhow::Result,
    grapharch_collectors_git::git::RepositoryOrigin,
    grapharch_core::{dataset::identity, source_file::SourceRoot},
    grapharch_render_engine::output_claim::{OutputClaim, OutputOwner},
    std::path::Path,
};

/// What a build of `source`, a canonical path, may replace: the output of
/// the same sources, also when an earlier version made it.
pub(crate) async fn output_claim(source: &Path) -> Result<OutputClaim> {
    let directory = if async_fs_io::metadata(source).await?.is_dir() {
        source
    } else {
        source.parent().unwrap_or(source)
    };
    let names = SourceRoot::enclosing(directory).await?;
    let place = names.file(source);
    // The kinds of project with an inferred name, and the file or directory
    // that named them.
    let named = [
        ("quick", place.clone()),
        ("mkdocs", names.file(directory.join("mkdocs.yml"))),
        (
            "mkdocs",
            names.file(directory.join("mkdocs.yaml")),
        ),
        ("mdbook", names.file(directory.join("book.toml"))),
    ];
    let mut earlier = Vec::new(); // bounded: spellings times kinds.
    for origin in RepositoryOrigin::enclosing(directory).await?.earlier() {
        for (kind, file) in &named {
            let file = origin.output_mark(file.name());
            let project =
                identity(&format!("{kind}-project"), &[file.as_str()]);
            let target =
                identity(&format!("{kind}-target"), &[project.as_str()]);
            earlier.push(OutputOwner {
                project: project.into_string(),
                target:  target.into_string(),
            });
        }
    }
    let checkout = RepositoryOrigin::of_directory(names.directory())?;
    let source = checkout.output_mark(place.name()).into_string();
    Ok(OutputClaim::of_source(source, earlier))
}
