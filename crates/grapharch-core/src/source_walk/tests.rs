use {
    super::{
        EverySource,
        SiteDefinitions,
        SourceBudget,
        SourceSelection,
        SourceWalk,
        inclusions::SourceInclusions,
    },
    std::path::Path,
};

fn markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext == "md" || ext == "ttl")
}

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn names(root: &Path, files: Vec<std::path::PathBuf>) -> Vec<String> {
    files
        .into_iter()
        .map(|path| {
            path.strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/")
        })
        .collect()
}

/// A `git archive` copy: ignore files but no `.git` directory.
fn archive() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    write(r, "README.md", "# Home");
    write(r, "docs/guide.md", "# Guide");
    write(r, ".gitignore", "generated/\n*.draft.md\n");
    write(r, "generated/api.md", "# Generated");
    write(r, "docs/notes.draft.md", "# Draft");
    write(r, ".grapharchignore", "docs/internal/\n");
    write(r, "docs/internal/secret.md", "# Internal");
    write(r, ".ignore", "scratch.md\n");
    write(r, "scratch.md", "# Scratch");
    write(r, "CLAUDE.md", "# Agent");
    write(r, "crates/a/AGENTS.md", "# Agent");
    write(r, "PLAN.md", "# Plan");
    write(r, "NPM_PUBLISH_STATUS.md", "# Status");
    write(r, ".github/workflows/readme.md", "# CI");
    write(r, "tests/fixtures/broken.ttl", "not RDF");
    write(r, "tests/data/case.ttl", "not RDF");
    write(r, "tests/README.md", "# How to test");
    write(r, "src/__snapshots__/a.md", "# Snapshot");
    write(r, "testdata/x.md", "# Data");
    write(r, "node_modules/p/README.md", "# Dependency");
    write(r, "_layouts/x.md", "# Layout");
    root
}

#[tokio::test]
async fn archive_copies_honour_ignore_files_and_default_exclusions() {
    let root = archive();
    let files = SourceWalk::new(root.path(), markdown)
        .select()
        .await
        .unwrap()
        .files;
    assert_eq!(names(root.path(), files), [
        "README.md",
        "docs/guide.md"
    ]);
}

#[tokio::test]
async fn inclusions_bring_default_exclusions_back() {
    let root = archive();
    let files = SourceWalk::new(root.path(), markdown)
        .with_inclusions(
            SourceInclusions::of(&["**/AGENTS.md", "tests/**"]).unwrap(),
        )
        .select()
        .await
        .unwrap()
        .files;
    let names = names(root.path(), files);
    assert!(
        names.contains(&"crates/a/AGENTS.md".to_owned()),
        "{names:?}"
    );
    assert!(names.contains(&"tests/fixtures/broken.ttl".to_owned()));
    assert!(!names.contains(&"CLAUDE.md".to_owned()));
    // Ignore files still apply: inclusions override only the defaults.
    assert!(!names.contains(&"generated/api.md".to_owned()));
}

/// The files whose name starts with `site` define the website.
struct NamedSite;

#[async_trait::async_trait]
impl SiteDefinitions for NamedSite {
    async fn contains(&self, path: &Path) -> anyhow::Result<bool> {
        Ok(path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("site")))
    }
}

/// Six files, of which `zone/site.ttl` defines the website.
fn quays() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for path in [
        "a/one.md",
        "a/two.md",
        "b/three.md",
        "b/four.md",
        "zone/site.ttl",
        "readme.md",
    ] {
        write(root.path(), path, "# Quay");
    }
    root
}

async fn selected(root: &Path, budget: u64) -> anyhow::Result<SourceSelection> {
    SourceWalk::new(root, markdown)
        .with_budget(SourceBudget::try_new(budget)?)
        .with_definitions(NamedSite)
        .select()
        .await
}

#[tokio::test]
async fn definitions_and_root_files_are_kept_before_the_others() {
    let root = quays();
    let selection = selected(root.path(), 4).await.unwrap();
    assert_eq!(names(root.path(), selection.files), [
        "a/one.md",
        "a/two.md",
        "readme.md",
        "zone/site.ttl"
    ]);
    let left_out = selection.left_out.unwrap();
    assert_eq!(left_out.count(), 2);
    let text = left_out.to_string();
    assert!(text.contains("b/four.md"), "{text}");
    assert!(text.contains("b/ (2)"), "{text}");
    let selection = selected(root.path(), 1).await.unwrap();
    assert_eq!(names(root.path(), selection.files), [
        "zone/site.ttl"
    ]);
    let selection = selected(root.path(), 6).await.unwrap();
    assert_eq!(selection.files.len(), 6);
    assert!(selection.left_out.is_none());
}

#[tokio::test]
async fn files_that_navigation_names_are_kept() {
    let root = quays();
    let selection = SourceWalk::new(root.path(), markdown)
        .with_budget(SourceBudget::try_new(1).unwrap())
        .with_navigated(["b/three.md".to_owned()].into())
        .select()
        .await
        .unwrap();
    assert_eq!(names(root.path(), selection.files), [
        "b/three.md"
    ]);
}

#[tokio::test]
async fn more_definitions_than_the_budget_are_an_error() {
    let root = quays();
    write(root.path(), "zone/site-two.ttl", "# Quay");
    let error = selected(root.path(), 1).await.unwrap_err().to_string();
    assert!(
        error.contains("ga:maxDiscoveredSources"),
        "{error}"
    );
    assert!(error.contains("--max-sources"), "{error}");
    assert!(SourceBudget::try_new(0).is_err());
    let error = SourceWalk::new(root.path(), markdown)
        .with_budget(SourceBudget::try_new(6).unwrap())
        .with_definitions(EverySource)
        .select()
        .await;
    assert!(error.is_err());
}

#[tokio::test]
async fn large_trees_are_not_capped_at_256_sources() {
    let root = tempfile::tempdir().unwrap();
    for index in 0..600 {
        write(
            root.path(),
            &format!("d{}/p{index}.md", index % 7),
            "# P",
        );
    }
    let files = SourceWalk::new(root.path(), markdown)
        .select()
        .await
        .unwrap()
        .files;
    assert_eq!(files.len(), 600);
}

#[cfg(unix)]
#[tokio::test]
async fn symbolic_links_are_not_followed() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "README.md", "# Home");
    std::os::unix::fs::symlink(
        root.path().join("README.md"),
        root.path().join("LINK.md"),
    )
    .unwrap();
    let files = SourceWalk::new(root.path(), markdown)
        .select()
        .await
        .unwrap()
        .files;
    assert_eq!(names(root.path(), files), ["README.md"]);
}

#[tokio::test]
async fn build_output_is_anchored_at_the_root_and_docs_named_build_stay() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "build/out.md", "# Output");
    write(root.path(), "target/doc.md", "# Output");
    write(
        root.path(),
        "docs/process/build/index.md",
        "# Build process",
    );
    write(
        root.path(),
        "docs/release/target/index.md",
        "# Targets",
    );
    let files = SourceWalk::new(root.path(), markdown)
        .select()
        .await
        .unwrap()
        .files;
    assert_eq!(names(root.path(), files), [
        "docs/process/build/index.md",
        "docs/release/target/index.md"
    ]);
}

#[tokio::test]
async fn explicit_navigation_wins_over_default_exclusions() {
    let root = archive();
    let files = SourceWalk::new(root.path(), markdown)
        .with_navigated(
            ["tests/README.md".to_owned(), "PLAN.md".to_owned()].into(),
        )
        .select()
        .await
        .unwrap()
        .files;
    let names = names(root.path(), files);
    assert!(
        names.contains(&"tests/README.md".to_owned()),
        "{names:?}"
    );
    assert!(names.contains(&"PLAN.md".to_owned()), "{names:?}");
    assert!(!names.contains(&"CLAUDE.md".to_owned()));
    assert!(
        !names.contains(&"generated/api.md".to_owned()),
        "ignore files still apply"
    );
}

#[tokio::test]
async fn a_walk_beneath_directories_finds_only_their_files() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    write(r, "README.md", "# Home");
    write(r, "cases/berths/use-case.ttl", "");
    write(r, "cases/berths/samples/berths.csv", "");
    write(r, "cases/berths/samples/.secret.csv", "");
    write(r, "cases/berths/_drafts/berths.csv", "");
    write(r, "cases/berths/ignored.csv", "");
    write(r, "cases/berths-old/berths.csv", "");
    write(r, "cases/notes.csv", "");
    write(r, "data/berths.csv", "");
    write(r, "quays/plan.xlsx", "");
    write(r, ".gitignore", "ignored.csv\n");
    let files = SourceWalk::new(r, |_| true)
        .beneath(vec![r.join("cases/berths"), r.join("quays")])
        .select()
        .await
        .unwrap()
        .files;
    assert_eq!(names(r, files), [
        "cases/berths/samples/berths.csv",
        "cases/berths/use-case.ttl",
        "quays/plan.xlsx",
    ]);
}
