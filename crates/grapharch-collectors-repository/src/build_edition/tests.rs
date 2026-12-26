//! The edition per state of the checkout and per CI run.
use {
    super::*,
    std::{collections::HashMap, process::Command},
};

fn git(root: &Path, arguments: &[&str]) {
    let done = Command::new("git")
        .current_dir(root)
        .args(["-c", "user.name=A", "-c", "user.email=a@example.org"])
        .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
        .args(arguments)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
}

/// A clone of `harbour/pilots`, whose default branch is `trunk`, and the
/// variables of the CI run that builds it.
struct Clone {
    root:      tempfile::TempDir,
    // bounded: the variables of one test.
    variables: HashMap<&'static str, String>,
}

impl Clone {
    /// One commit on `trunk`, without a record of what the default branch is,
    /// as CI checkouts are.
    fn new() -> Self {
        let clone = Self {
            root:      tempfile::tempdir().unwrap(),
            variables: HashMap::new(),
        };
        std::fs::write(clone.path().join("page.md"), "# Pilots").unwrap();
        clone.git(&["init", "--quiet", "-b", "trunk"]);
        clone.git(&["add", "."]);
        clone.git(&["commit", "--quiet", "-m", "one"]);
        clone.git(&[
            "remote",
            "add",
            "origin",
            "https://github.com/Harbour/pilots.git",
        ]);
        clone
    }

    /// As `git clone` leaves it.
    fn knowing_the_default_branch() -> Self {
        let clone = Self::new();
        clone.git(&["update-ref", "refs/remotes/origin/trunk", "HEAD"]);
        clone.git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/trunk",
        ]);
        clone
    }

    fn path(&self) -> &Path { self.root.path() }

    fn git(&self, arguments: &[&str]) { git(self.path(), arguments); }

    fn commit(&self) {
        self.git(&["commit", "--quiet", "--allow-empty", "-m", "more"]);
    }

    fn detach(&self) { self.git(&["checkout", "--quiet", "--detach"]); }

    fn with(mut self, variables: &[(&'static str, &str)]) -> Self {
        self.variables.extend(
            variables
                .iter()
                .map(|(name, value)| (*name, (*value).to_owned())),
        );
        self
    }

    /// A GitHub Actions run for `reference`, with `event` as its event file.
    /// The checkout is detached.
    fn on_github(self, reference: &str, event: &str) -> Self {
        self.detach();
        let file = self.path().join(".git/event.json");
        std::fs::write(&file, event).unwrap();
        let file = file.to_str().unwrap().to_owned();
        self.with(&[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_REPOSITORY", "harbour/pilots"),
            ("GITHUB_REF", reference),
            ("GITHUB_EVENT_PATH", &file),
        ])
    }

    fn on_gitlab(self, variables: &[(&'static str, &str)]) -> Self {
        self.detach();
        self.with(&[
            ("GITLAB_CI", "true"),
            ("CI_PROJECT_PATH", "harbour/pilots"),
            ("CI_DEFAULT_BRANCH", "trunk"),
        ])
        .with(variables)
    }

    async fn evidence(&self) -> EditionEvidence {
        EditionEvidence::from_lookup(self.path(), |name| {
            self.variables.get(name).cloned()
        })
        .await
    }

    /// The suffix of the edition; none for the default one.
    async fn edition(&self) -> Option<String> {
        suffix(self.evidence().await.edition())
    }

    /// The suffix of the edition of the content at `reference`.
    async fn edition_at(&self, reference: &str) -> Option<String> {
        let evidence = self.evidence().await;
        suffix(evidence.edition_at(self.path(), reference).await)
    }
}

fn suffix(edition: Edition) -> Option<String> {
    match edition {
        Edition::Default => None,
        Edition::Named(slug) => Some(slug.as_str().to_owned()),
    }
}

const PUSH: &str = r#"{"repository": {"full_name": "Harbour/pilots",
    "default_branch": "trunk"}}"#;

#[tokio::test]
async fn outside_git_there_is_no_suffix() {
    let root = tempfile::tempdir().unwrap();
    // The variables of a run are about the repository of that run only.
    let evidence = EditionEvidence::from_lookup(root.path(), |name| {
        (name == "GITHUB_ACTIONS").then(|| "true".to_owned())
    })
    .await;
    assert_eq!(evidence.edition(), Edition::Default);
    assert_eq!(evidence.git_directory(), None);
}

#[tokio::test]
async fn a_branch_beside_the_default_one_gives_its_slug() {
    let clone = Clone::knowing_the_default_branch();
    assert_eq!(clone.edition().await, None);
    clone.git(&["checkout", "--quiet", "-b", "feature/New_Quay"]);
    assert_eq!(
        clone.edition().await.as_deref(),
        Some("feature-new-quay")
    );
    // The two branches have one slug, which the documentation says.
    clone.git(&["checkout", "--quiet", "-b", "feature-new-quay"]);
    assert_eq!(
        clone.edition().await.as_deref(),
        Some("feature-new-quay")
    );
}

#[tokio::test]
async fn a_branch_without_letters_of_a_slug_is_an_edition_too() {
    let clone = Clone::knowing_the_default_branch();
    clone.git(&["checkout", "--quiet", "-b", "港"]);
    let first = clone.edition().await.expect("not the default branch");
    clone.git(&["checkout", "--quiet", "-b", "湾"]);
    assert_ne!(clone.edition().await, Some(first));
}

#[tokio::test]
async fn an_unknown_default_branch_gives_no_suffix() {
    let clone = Clone::new();
    clone.git(&["checkout", "--quiet", "-b", "feature"]);
    assert_eq!(clone.edition().await, None);
    clone.detach();
    assert_eq!(clone.edition().await, None);
    clone.git(&["tag", "v1.0.0"]);
    assert_eq!(clone.edition().await, None);
}

#[tokio::test]
async fn a_repository_without_commits_gives_no_suffix() {
    let root = tempfile::tempdir().unwrap();
    git(root.path(), &["init", "--quiet"]);
    let evidence = EditionEvidence::from_lookup(root.path(), |_| None).await;
    assert_eq!(evidence.edition(), Edition::Default);
}

#[tokio::test]
async fn a_checked_out_tag_gives_its_version() {
    let clone = Clone::knowing_the_default_branch();
    clone.git(&["tag", "v1.1.0"]);
    // The branch is checked out, and the tag happens to be on its commit.
    assert_eq!(clone.edition().await, None);
    clone.detach();
    assert_eq!(clone.edition().await, None, "the tip of trunk");
    clone.commit();
    clone.git(&["tag", "-a", "v1.2.0", "-m", "Release"]);
    assert_eq!(clone.edition().await.as_deref(), Some("1-2-0"));
    clone.git(&["tag", "stable"]);
    assert_eq!(clone.edition().await, None, "which tag is meant?");
}

#[tokio::test]
async fn github_names_the_default_branch_in_its_event() {
    let clone = Clone::new().on_github("refs/heads/trunk", PUSH);
    assert_eq!(clone.edition().await, None);
    // A tag on that commit does not make it a build of the tag.
    clone.git(&["tag", "v1.2.0"]);
    assert_eq!(clone.edition().await, None);
    let clone = Clone::new().on_github("refs/heads/feature/quay", PUSH);
    assert_eq!(
        clone.edition().await.as_deref(),
        Some("feature-quay")
    );
}

#[tokio::test]
async fn a_github_pull_request_gives_its_number() {
    let clone = Clone::new().on_github("refs/pull/23/merge", "{}");
    assert_eq!(clone.edition().await.as_deref(), Some("pr-23"));
    // `pull_request_target` runs on the base branch.
    let event = r#"{"pull_request": {"number": 24, "head": {"repo": null}},
        "repository": {"default_branch": "trunk"}}"#;
    let clone = Clone::new().on_github("refs/heads/trunk", event);
    assert_eq!(clone.edition().await.as_deref(), Some("pr-24"));
}

#[tokio::test]
async fn a_checkout_of_the_fork_belongs_to_the_pull_request() {
    let event = r#"{"pull_request": {"number": 25, "head":
        {"repo": {"full_name": "visitor/pilots"}}}}"#;
    let clone = Clone::new().on_github("refs/pull/25/merge", event);
    clone.git(&[
        "remote",
        "set-url",
        "origin",
        "git@github.com:visitor/pilots.git",
    ]);
    assert_eq!(clone.edition().await.as_deref(), Some("pr-25"));
}

#[tokio::test]
async fn a_github_tag_build_gives_the_version() {
    for (tag, edition) in [
        ("v1.2.0", "1-2-0"),
        ("2.0.0-rc.1", "2-0-0-rc-1"),
        ("voyage", "voyage"),
        ("charts/v3.1", "charts-v3-1"),
    ] {
        let clone = Clone::new().on_github(&format!("refs/tags/{tag}"), PUSH);
        assert_eq!(clone.edition().await.as_deref(), Some(edition));
    }
}

#[tokio::test]
async fn a_run_may_check_out_another_branch_than_its_own() {
    let clone = Clone::new().on_github("refs/heads/trunk", PUSH);
    clone.git(&["checkout", "--quiet", "-b", "feature"]);
    assert_eq!(clone.edition().await.as_deref(), Some("feature"));
}

#[tokio::test]
async fn a_run_says_nothing_about_other_repositories() {
    let clone = Clone::new()
        .on_github("refs/pull/23/merge", "{}")
        .with(&[("GITHUB_REPOSITORY", "harbour/tugs")]);
    assert_eq!(clone.edition().await, None);
    let clone = clone.with(&[("GITHUB_REPOSITORY", "pilots")]);
    assert_eq!(
        clone.edition().await.as_deref(),
        Some("pr-23"),
        "GitLab may have a path before the group"
    );
    let clone = clone.with(&[("GITHUB_REPOSITORY", "ilots")]);
    assert_eq!(clone.edition().await, None);
}

#[tokio::test]
async fn a_run_without_a_readable_event_is_not_certain() {
    for event in ["", "[]", r#"{"pull_request": {"number": 0}}"#] {
        let clone = Clone::new().on_github("refs/heads/feature", event);
        assert_eq!(clone.edition().await, None, "{event}");
    }
    // Git may know the default branch where the event does not.
    let clone = Clone::knowing_the_default_branch()
        .on_github("refs/heads/feature", "{}");
    assert_eq!(clone.edition().await.as_deref(), Some("feature"));
}

#[tokio::test]
async fn gitlab_has_a_variable_for_each_case() {
    for (variables, edition) in [
        (&[("CI_COMMIT_BRANCH", "trunk")][..], None),
        (
            &[("CI_COMMIT_BRANCH", "feature/quay")],
            Some("feature-quay"),
        ),
        (&[("CI_MERGE_REQUEST_IID", "7")], Some("pr-7")),
        (&[("CI_COMMIT_TAG", "v1.2.0")], Some("1-2-0")),
    ] {
        let clone = Clone::new().on_gitlab(variables);
        assert_eq!(clone.edition().await.as_deref(), edition);
    }
}

#[tokio::test]
async fn each_revision_has_its_own_edition_whatever_is_built() {
    let clone = Clone::knowing_the_default_branch();
    clone.git(&["branch", "main"]);
    clone.git(&["tag", "v1.2.0"]);
    let expected = [
        ("trunk", None),
        ("origin/trunk", None),
        ("main", Some("main")),
        ("refs/heads/main", Some("main")),
        ("v1.2.0", Some("1-2-0")),
        ("refs/tags/v1.2.0", Some("1-2-0")),
        // Only `origin` has it.
        ("feature/quay", Some("feature-quay")),
        ("0123456789abcdef0123456789abcdef01234567", None),
    ];
    for (reference, edition) in expected {
        assert_eq!(
            clone.edition_at(reference).await.as_deref(),
            edition,
            "{reference}"
        );
    }
    clone.git(&["checkout", "--quiet", "main"]);
    assert_eq!(clone.edition_at("trunk").await, None);
    // A CI checkout does not record the default branch; its run knows it.
    let clone = Clone::new();
    clone.git(&["branch", "main"]);
    assert_eq!(
        clone.edition_at("main").await,
        None,
        "not certain"
    );
    let clone = clone.on_github("refs/pull/23/merge", PUSH);
    assert_eq!(clone.edition_at("trunk").await, None);
    assert_eq!(
        clone.edition_at("main").await.as_deref(),
        Some("main")
    );
}

#[tokio::test]
async fn a_revision_outside_git_has_no_suffix() {
    let root = tempfile::tempdir().unwrap();
    let evidence = EditionEvidence::from_lookup(root.path(), |_| None).await;
    assert_eq!(
        evidence.edition_at(root.path(), "main").await,
        Edition::Default
    );
}
