//! One authored use-case page with a mistake never costs the rest of the
//! website: what cannot be shown is left out, a quality issue names the file
//! and the reason, and only `--strict` and `--fail-fast` fail the build.
use {
    crate::site_fixture::test_ekgids,
    anyhow::Result,
    std::{path::Path, process::Output},
    tokio::process::Command,
};

const PROJECT: &str = r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix dct:<http://purl.org/dc/terms/> .
<urn:cases:project> a ga:Project ; dct:title "Cases" ; ga:scope <urn:cases:scope> ; ga:collector <urn:cases:collector> ; ga:target <urn:cases:site> .
<urn:cases:collector> a ga:CollectorUse ; ga:collectorType ga:AuthoredUseCasesCollector ; ga:source "cases" .
<urn:cases:scope> a ga:Scope .
<urn:cases:profile> a ga:Profile .
<urn:cases:site> a ga:Target ; dct:title "Cases" ; ga:scope <urn:cases:scope> ; ga:profile <urn:cases:profile> ; ga:renderer ga:WebsiteRenderer ; ga:destination "site" .
"#;

struct Project {
    directory: tempfile::TempDir,
}

impl Project {
    /// A valid use case `/customer` with a part `/customer/identity`.
    fn new() -> Result<Self> {
        let project = Self { directory: tempfile::tempdir()? };
        project.write("source/project.ttl", PROJECT)?;
        project.write("source/index.md", "# Catalogue\n")?;
        project.case("customer/index", "Customer", "is-part-of: []")?;
        project.case("customer/identity", "Identity", "is-used-in: []")?;
        Ok(project)
    }

    fn write(&self, path: &str, body: &str) -> Result<()> {
        let path = self.directory.path().join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(std::fs::write(path, body)?)
    }

    /// A page whose frontmatter is complete, with `relations`.
    fn case(&self, name: &str, title: &str, relations: &str) -> Result<()> {
        self.identified(name, title, &test_ekgids::ekgid(name), relations)
    }

    /// A page that states `ekgid`.
    fn identified(
        &self,
        name: &str,
        title: &str,
        ekgid: &str,
        relations: &str,
    ) -> Result<()> {
        self.write(
            &format!("source/cases/{name}.md"),
            &format!(
                "---\ntitle: {title}\nsummary: Summary of {title}.\nekgid: \
                 {ekgid}\n{relations}\n---\n\nProse of {title}.\n"
            ),
        )
    }

    /// Every source file with its bytes.
    fn sources(&self) -> Vec<(std::path::PathBuf, Vec<u8>)> {
        fn files(
            directory: &Path,
            found: &mut Vec<(std::path::PathBuf, Vec<u8>)>,
        ) {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    files(&path, found);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    found.push((path, bytes));
                }
            }
        }
        let mut found = Vec::new();
        files(&self.directory.path().join("source"), &mut found);
        found.sort();
        found
    }

    async fn build(&self, flag: Option<&str>) -> Result<Output> {
        let root = self.directory.path();
        Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .arg("build")
            .arg(root.join("source"))
            .arg("--output")
            .arg(root.join("out"))
            .arg("--offline")
            .args(flag)
            .output()
            .await?)
    }

    async fn published(&self) -> Result<Site> {
        let output = self.build(None).await?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(Site { root: self.directory.path().join("out/site") })
    }
}

struct Site {
    root: std::path::PathBuf,
}

impl Site {
    fn page(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(Path::new(path)))
            .unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    fn case(&self, name: &str) -> String {
        self.page(&format!("cases/{name}/index.html"))
    }

    /// The report says each of `texts`.
    fn reports(&self, texts: &[&str]) {
        let report = self.page("quality-issues.html");
        for text in texts {
            assert!(
                report.contains(text),
                "{text} is not reported: {report}"
            );
        }
    }

    /// The valid use cases have their relationships.
    fn shows_the_valid_cases(&self) {
        for (name, title) in
            [("customer", "Customer"), ("customer/identity", "Identity")]
        {
            let page = self.case(name);
            assert!(page.contains(&format!("Prose of {title}.")));
            assert!(page.contains("Use-case relationships"), "{name}");
        }
    }
}

#[tokio::test]
async fn an_invalid_page_keeps_its_text_and_loses_its_relationships()
-> Result<()> {
    let project = Project::new()?;
    project.write(
        "source/cases/broken.md",
        "---\ntitle: Broken\n---\n\nProse without a summary.\n",
    )?;
    project.case(
        "reuse",
        "Reuse",
        "is-used-in: ['/broken', '/customer']",
    )?;
    project.case("part", "Part", "is-part-of: ['/broken']")?;
    let site = project.published().await?;
    site.shows_the_valid_cases();
    let broken = site.case("broken");
    assert!(broken.contains("Prose without a summary."));
    assert!(!broken.contains("Use-case relationships"));
    for name in ["reuse", "part"] {
        assert!(site.case(name).contains("Use-case relationships"));
    }
    site.reports(&[
        "collection-failed",
        "cases/broken.md",
        "summary",
        "use-case-unknown-dependency",
        "cases/reuse.md",
        "use-case-unknown-parent",
        "cases/part.md",
    ]);
    Ok(())
}

#[tokio::test]
async fn missing_targets_and_cycles_cost_only_the_relation() -> Result<()> {
    let project = Project::new()?;
    project.case("lost", "Lost", "is-part-of: ['/missing']")?;
    project.case("first", "First", "is-part-of: ['/second']")?;
    project.case("second", "Second", "is-part-of: ['/first']")?;
    let site = project.published().await?;
    site.shows_the_valid_cases();
    for name in ["lost", "first", "second"] {
        assert!(
            site.case(name).contains("Use-case relationships"),
            "{name}"
        );
    }
    site.reports(&[
        "use-case-unknown-parent",
        "cases/lost.md",
        "/missing",
        "use-case-parent-cycle",
        "cases/first.md",
    ]);
    Ok(())
}

#[tokio::test]
async fn several_parents_and_two_files_for_one_case_are_left_out() -> Result<()>
{
    let project = Project::new()?;
    project.case(
        "torn",
        "Torn",
        "is-part-of: ['/customer', '/customer/identity']",
    )?;
    project.case("twice", "Twice", "is-part-of: []")?;
    // Two pages with one address stop any website, so this has its own.
    project.case(
        "twice/index",
        "Twice again",
        "is-part-of: []\npermalink: /twice-again/",
    )?;
    let site = project.published().await?;
    site.shows_the_valid_cases();
    let torn = site.case("torn");
    assert!(torn.contains("Prose of Torn."));
    assert!(!torn.contains("Use-case relationships"));
    site.reports(&[
        "cases/torn.md",
        "one ownership parent",
        "cases/twice.md",
        "cases/twice/index.md",
        "use case /twice is also described by cases/twice/index.md",
        "use case /twice is also described by cases/twice.md",
    ]);
    Ok(())
}

#[tokio::test]
async fn a_use_case_whose_page_cannot_be_published_is_named_without_a_link()
-> Result<()> {
    let project = Project::new()?;
    // The use case is valid, but the website has no such address.
    project.case(
        "hidden",
        "Hidden",
        "is-part-of: []\npermalink: ../hidden/",
    )?;
    project.case("part", "Part", "is-part-of: ['/hidden']")?;
    let site = project.published().await?;
    site.shows_the_valid_cases();
    assert!(!site.root.join("cases/hidden").exists());
    let part = site.case("part");
    assert!(part.contains("Hidden"));
    assert!(!part.contains("hidden/"));
    site.reports(&[
        "use-case-without-page",
        "cases/hidden.md",
        "collection-failed",
    ]);
    Ok(())
}

#[tokio::test]
async fn strict_and_fail_fast_builds_fail() -> Result<()> {
    for flag in ["--strict", "--fail-fast"] {
        let project = Project::new()?;
        project.write("source/cases/broken.md", "# No frontmatter\n")?;
        let output = project.build(Some(flag)).await?;
        assert!(!output.status.success(), "{flag}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("broken.md"), "{flag}: {stderr}");
    }
    Ok(())
}

#[tokio::test]
async fn a_corrected_page_gets_its_relationships_back() -> Result<()> {
    let project = Project::new()?;
    project.write("source/cases/later.md", "# Later\n")?;
    project.case("part", "Part", "is-part-of: ['/later']")?;
    project.published().await?;
    project.case("later", "Later", "is-part-of: []")?;
    let site = project.published().await?;
    assert!(site.case("later").contains("Use-case relationships"));
    assert!(site.case("part").contains("cases/later/#use-case"));
    assert!(!site.root.join("quality-issues.html").exists());
    Ok(())
}

#[tokio::test]
async fn a_page_without_a_valid_ekgid_is_an_error_and_keeps_its_relationships()
-> Result<()> {
    let project = Project::new()?;
    project.write(
        "source/cases/unnamed.md",
        "---\ntitle: Unnamed\nsummary: Summary of Unnamed.\nis-part-of: \
         ['/customer']\n---\n\nProse of Unnamed.\n",
    )?;
    project.identified(
        "random",
        "Random",
        "urn:uuid:0b0e6c1e-5d3a-4f6b-9c1d-2e7a8b9c0d1e",
        "is-part-of: ['/customer']",
    )?;
    project.identified("words", "Words", "the customer", "is-part-of: []")?;
    // Two pages with the EKGID of one.
    project.identified(
        "copy",
        "Copy",
        &test_ekgids::ekgid("customer/identity"),
        "is-part-of: []",
    )?;
    let before = project.sources();
    let site = project.published().await?;
    site.shows_the_valid_cases();
    for name in ["unnamed", "random", "words", "copy"] {
        assert!(
            site.case(name).contains("Use-case relationships"),
            "{name}"
        );
    }
    site.reports(&[
        "ekgid-missing",
        "cases/unnamed.md",
        "a use case has no identifier: its page states no ekgid",
        "ekgid-wrong",
        "cases/random.md",
        "the identifier urn:uuid:0b0e6c1e-5d3a-4f6b-9c1d-2e7a8b9c0d1e of a \
         use case is no EKGID: it is a UUID of version 4, and an EKGID is of \
         version 7",
        "cases/words.md",
        "the identifier the customer of a use case is no EKGID: it does not \
         start with urn:uuid:",
        "ekgid-duplicate",
        "identifies 2 things: a use case in cases/copy.md and a use case in \
         cases/customer/identity.md",
    ]);
    assert_eq!(project.sources(), before);
    let strict = project.build(Some("--strict")).await?;
    assert!(!strict.status.success());
    Ok(())
}
