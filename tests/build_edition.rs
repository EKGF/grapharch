//! `grapharch build` finds the edition from the CI run and Git, names the
//! PDFs of its targets after it, links to them, and records it in its plan.
#[path = "support/harbour.rs"]
mod harbour;
#[path = "support/output_plan.rs"]
mod output_plan;

use {
    anyhow::{Result, ensure},
    output_plan::{Planned, planned, written},
    std::{collections::BTreeMap, path::PathBuf, process::Command},
};

/// The first part of the names of the variables of the CI systems that this
/// test may itself run in.
const CI: [&str; 3] = ["GITHUB_", "GITLAB_", "CI_"];

/// A clone of `example/harbour`, whose default branch is `trunk`.
struct Harbour {
    root: tempfile::TempDir,
}

impl Harbour {
    fn new(definitions: &str) -> Result<Self> {
        let harbour = Self { root: tempfile::tempdir()? };
        harbour::write(&harbour.source(), definitions)?;
        Ok(harbour)
    }

    /// Commit everything on `trunk` and check out `branch`.
    fn on_branch(self, branch: &str) -> Result<Self> {
        for arguments in [
            &["init", "-q", "-b", "trunk"][..],
            &["add", "."],
            &["commit", "-q", "-m", "Add"],
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/example/harbour.git",
            ],
            &["update-ref", "refs/remotes/origin/trunk", "HEAD"],
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/trunk",
            ],
            &["checkout", "-q", "-B", branch],
        ] {
            let status = Command::new("git")
                .args(["-c", "user.name=Test"])
                .args(["-c", "user.email=t@example.org"])
                .args(["-c", "commit.gpgsign=false"])
                .args(arguments)
                .current_dir(self.source())
                .status()?;
            ensure!(status.success(), "git {arguments:?}");
        }
        Ok(self)
    }

    fn source(&self) -> PathBuf { self.root.path().join("source") }

    fn output(&self) -> PathBuf { self.root.path().join("output") }

    /// Build in the environment `variables`, and return the plan, which must
    /// name what the build wrote, with the messages.
    fn build(
        &self,
        variables: &[(&str, &str)],
    ) -> Result<(BTreeMap<String, Planned>, String)> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
        for (variable, _) in std::env::vars_os() {
            let name = variable.to_string_lossy();
            if CI.iter().any(|system| name.starts_with(system)) {
                command.env_remove(&variable);
            }
        }
        let result = command
            .args(["build", "--offline"])
            .arg(self.source())
            .arg("--output")
            .arg(self.output())
            .envs(variables.iter().copied())
            .output()?;
        let messages = String::from_utf8_lossy(&result.stderr).into_owned();
        ensure!(result.status.success(), "{messages}");
        let plan = planned(&self.output())?;
        let addresses = plan
            .values()
            .filter(|output| output.kind() != "RdfOutput")
            .map(|output| output.path().to_owned())
            .collect();
        assert_eq!(
            written(&self.output())?,
            addresses,
            "written, then planned"
        );
        Ok((plan, messages))
    }

    fn page(&self, path: &str) -> Result<String> {
        Ok(std::fs::read_to_string(self.output().join(path))?)
    }
}

/// The edition that every output of `plan` states.
fn edition(plan: &BTreeMap<String, Planned>) -> Option<&str> {
    let mut editions: Vec<_> = plan.values().map(Planned::edition).collect();
    editions.dedup();
    assert_eq!(editions.len(), 1, "one edition: {plan:?}");
    editions[0]
}

#[test]
fn a_build_outside_git_or_of_the_default_branch_has_no_suffix() -> Result<()> {
    for harbour in [
        Harbour::new(&harbour::contained())?,
        Harbour::new(&harbour::contained())?.on_branch("trunk")?,
    ] {
        let (plan, _) = harbour.build(&[])?;
        assert_eq!(edition(&plan), None);
        assert!(
            plan.contains_key("site/pdf/example-spec-pdf.pdf"),
            "{plan:?}"
        );
    }
    Ok(())
}

#[test]
fn a_branch_names_the_pdfs_and_the_links_to_them() -> Result<()> {
    let harbour =
        Harbour::new(&harbour::contained())?.on_branch("feature/Quay")?;
    let (plan, _) = harbour.build(&[])?;
    assert_eq!(edition(&plan), Some("feature-quay"));
    let pdf = "site/pdf/example-spec-pdf-feature-quay.pdf";
    assert!(plan.contains_key(pdf), "{plan:?}");
    // The website and its own PDF keep their addresses.
    assert!(plan.contains_key("site/harbour.pdf"), "{plan:?}");
    Ok(())
}

#[test]
fn a_specification_within_a_website_has_the_edition_too() -> Result<()> {
    let harbour = Harbour::new(&harbour::hosted())?.on_branch("quay")?;
    let (plan, _) = harbour.build(&[])?;
    assert_eq!(edition(&plan), Some("quay"));
    let pdf = "example-spec-vocabulary-quay.pdf";
    assert!(
        plan.contains_key(&format!("site/spec/develop/{pdf}")),
        "{plan:?}"
    );
    let page = harbour.page("site/spec/develop/index.html")?;
    assert!(page.contains(pdf), "the page links its PDF");
    assert!(!page.contains("example-spec-vocabulary.pdf"));
    Ok(())
}

#[test]
fn a_pull_request_on_github_gives_its_number() -> Result<()> {
    let harbour = Harbour::new(&harbour::hosted())?.on_branch("quay")?;
    let (plan, _) = harbour.build(&[
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_SERVER_URL", "https://github.com"),
        ("GITHUB_REPOSITORY", "example/harbour"),
        ("GITHUB_RUN_ID", "1"),
        ("GITHUB_RUN_ATTEMPT", "1"),
        ("GITHUB_WORKFLOW", "Pages"),
        ("GITHUB_REF", "refs/pull/23/merge"),
    ])?;
    assert_eq!(edition(&plan), Some("pr-23"));
    Ok(())
}

/// The overlay's word goes before what Git says. One that is no edition is
/// reported, and Git is asked after all.
#[test]
fn an_overlay_can_state_the_edition() -> Result<()> {
    for (stated, expected, reported) in [
        ("\"draft\"", Some("draft"), false),
        ("\"default\"", None, false),
        ("\"Final Draft\"", Some("quay"), true),
        ("\"one\" , \"two\"", Some("quay"), true),
    ] {
        let harbour = Harbour { root: tempfile::tempdir()? };
        std::fs::create_dir_all(harbour.source().join(".grapharch"))?;
        std::fs::write(harbour.source().join("README.md"), "# Harbour\n")?;
        std::fs::write(
            harbour.source().join(".grapharch/project.ttl"),
            format!(
                "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                 .\n<urn:overlay> a ga:SiteOverlay ; ga:edition {stated} .\n"
            ),
        )?;
        let (plan, messages) = harbour.on_branch("quay")?.build(&[])?;
        assert_eq!(edition(&plan), expected, "{stated}");
        assert_eq!(
            messages.contains("invalid-edition") &&
                messages.contains(".grapharch/project.ttl"),
            reported,
            "{messages}"
        );
    }
    Ok(())
}

/// A project says the same as an overlay, in one of its own files. A copy of
/// somebody else's file does not name the files of this build.
#[test]
fn a_project_can_state_the_edition() -> Result<()> {
    for (file, expected, reported) in [
        (".grapharch/project.ttl", Some("draft"), false),
        ("copies/project.ttl", Some("quay"), true),
    ] {
        let harbour = Harbour { root: tempfile::tempdir()? };
        let path = harbour.source().join(file);
        std::fs::create_dir_all(path.with_file_name(""))?;
        std::fs::write(harbour.source().join("README.md"), "# Harbour\n")?;
        std::fs::write(
            path,
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n[] a \
             ga:Project ; ga:edition \"draft\" .\n",
        )?;
        let (plan, messages) = harbour.on_branch("quay")?.build(&[])?;
        assert_eq!(edition(&plan), expected, "{file}");
        assert_eq!(
            messages.contains("unusable-grapharch-hint") &&
                messages.contains("ga:edition"),
            reported,
            "{messages}"
        );
    }
    Ok(())
}

#[test]
fn a_project_with_targets_can_state_the_edition() -> Result<()> {
    let stated = |value: &str| {
        format!(
            "{}\n<urn:example:project> \
             <https://ekgf.org/ontology/grapharch#edition> \"{value}\" .\n",
            harbour::contained()
        )
    };
    let harbour = Harbour::new(&stated("draft"))?.on_branch("quay")?;
    let (plan, _) = harbour.build(&[])?;
    assert_eq!(edition(&plan), Some("draft"));
    let pdf = "site/pdf/example-spec-pdf-draft.pdf";
    assert!(plan.contains_key(pdf), "{plan:?}");
    let harbour = Harbour::new(&stated("Final Draft"))?.on_branch("quay")?;
    let error = harbour.build(&[]).expect_err("no edition").to_string();
    assert!(error.contains("Final Draft"), "{error}");
    Ok(())
}

/// An output directory describes the last build: the PDFs of an earlier
/// edition are gone, from the plan and from the directory. `Harbour::build`
/// compares the two.
#[test]
fn another_edition_replaces_the_pdfs_of_the_last_one() -> Result<()> {
    for definitions in [harbour::contained(), harbour::hosted()] {
        let harbour = Harbour::new(&definitions)?.on_branch("trunk")?;
        let (first, _) = harbour.build(&[])?;
        let (preview, _) = harbour.build(&[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_SERVER_URL", "https://github.com"),
            ("GITHUB_REPOSITORY", "example/harbour"),
            ("GITHUB_RUN_ID", "1"),
            ("GITHUB_RUN_ATTEMPT", "1"),
            ("GITHUB_WORKFLOW", "Pages"),
            ("GITHUB_REF", "refs/pull/23/merge"),
        ])?;
        assert!(preview.keys().any(|path| path.ends_with("-pr-23.pdf")));
        let (last, _) = harbour.build(&[])?;
        assert_eq!(
            first.keys().collect::<Vec<_>>(),
            last.keys().collect::<Vec<_>>()
        );
    }
    Ok(())
}
