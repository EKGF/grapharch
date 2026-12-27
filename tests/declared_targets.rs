//! `grapharch build` on a project that declares several publication targets:
//! each is published at its declared place, two in one place are refused, and
//! one that cannot be built does not take the others with it.
use {
    anyhow::Result,
    std::{
        path::{Path, PathBuf},
        process::Output,
    },
    tokio::process::Command,
};

#[path = "support/harbour.rs"]
mod harbour;

struct Project {
    root: tempfile::TempDir,
}

impl Project {
    fn new(definitions: &str) -> Result<Self> {
        let root = tempfile::tempdir()?;
        harbour::write(&root.path().join("source"), definitions)?;
        Ok(Self { root })
    }

    fn source(&self) -> PathBuf { self.root.path().join("source") }

    fn output(&self, path: &str) -> PathBuf {
        self.root.path().join("output").join(path)
    }

    async fn build(&self, arguments: &[&str]) -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(self.source())
            .arg("--output")
            .arg(self.root.path().join("output"))
            .args(arguments)
            .output()
            .await?)
    }

    fn read(&self, path: &str) -> Result<String> {
        Ok(std::fs::read_to_string(self.output(path))?)
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn passed(output: &Output) {
    assert!(output.status.success(), "{}", stderr(output));
}

/// The page that `build` says to open.
fn opened(output: &Output) -> PathBuf {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("Open ").map(PathBuf::from))
        .expect("the build names the page to open")
}

fn is(path: &Path, expected: &Path) -> Result<()> {
    assert_eq!(path.canonicalize()?, expected.canonicalize()?);
    Ok(())
}

#[tokio::test]
async fn contained_targets_are_published_beneath_the_website() -> Result<()> {
    let project = Project::new(&harbour::contained())?;
    let output = project.build(&[]).await?;
    passed(&output);
    for file in [
        "site/index.html",
        "site/guide/index.html",
        "site/spec/main/index.html",
        "site/pdf/example-spec-pdf.pdf",
        "site/rdf/harbour.ttl",
        "documentation.site.nq",
        "documentation.site.spec.main.nq",
        "documentation.site.pdf.nq",
        "documentation.site.rdf.nq",
    ] {
        assert!(project.output(file).is_file(), "{file}");
    }
    assert!(!project.output("index.html").exists());
    is(
        &opened(&output),
        &project.output("site/index.html"),
    )?;
    // A second build replaces every publication in place.
    passed(&project.build(&[]).await?);
    assert!(project.output("site/spec/main/index.html").is_file());
    Ok(())
}

async fn git(directory: &Path, arguments: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(["-c", "user.name=Test"])
        .args(["-c", "user.email=test@example.org"])
        .args(["-c", "commit.gpgsign=false"])
        .args(["-c", "protocol.file.allow=always"])
        .args(arguments)
        .output()
        .await?;
    passed(&output);
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// The documented folder need not be the root of its repository. In a linked
/// worktree and in a submodule, the `.git` of that root is a file.
#[tokio::test]
async fn a_folder_of_a_repository_publishes_its_targets() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = |name: &str| root.path().join(name);
    let text = |name: &str| path(name).display().to_string();
    harbour::write(
        &path("harbour/documentation"),
        &harbour::separate(),
    )?;
    std::fs::write(
        path("harbour/elsewhere.ttl"),
        "<urn:test:elsewhere> a <http://www.w3.org/2002/07/owl#Ontology> .\n",
    )?;
    git(root.path(), &["init", "-q", "harbour"]).await?;
    let harbour = path("harbour");
    git(&harbour, &["add", "."]).await?;
    git(&harbour, &["commit", "-q", "-m", "describe it"]).await?;
    let commit = git(&harbour, &["rev-parse", "HEAD"]).await?;
    git(&harbour, &[
        "worktree",
        "add",
        "-q",
        "--detach",
        &text("worktree"),
    ])
    .await?;
    git(root.path(), &["init", "-q", "port"]).await?;
    git(&path("port"), &[
        "submodule",
        "--quiet",
        "add",
        &text("harbour"),
        "parts/harbour",
    ])
    .await?;

    for checkout in ["harbour", "worktree", "port/parts/harbour"] {
        let output = path("output").join(checkout);
        let built = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(path(checkout).join("documentation"))
            .arg("--output")
            .arg(&output)
            .output()
            .await?;
        assert!(
            built.status.success(),
            "{checkout}: {}",
            stderr(&built)
        );
        assert!(output.join("specification/index.html").is_file());
        assert!(output.join("pdf/example-spec-pdf.pdf").is_file());
        let graph = std::fs::read_to_string(
            output.join("documentation.specification.nq"),
        )?;
        assert!(
            graph.contains(&commit),
            "{checkout}: the graph names the commit"
        );
        assert!(
            !graph.contains("urn:test:elsewhere"),
            "{checkout}: only the folder is read"
        );
    }
    Ok(())
}

#[tokio::test]
async fn separate_targets_are_listed_on_an_overview() -> Result<()> {
    let project = Project::new(&harbour::separate())?;
    let output = project.build(&[]).await?;
    passed(&output);
    is(&opened(&output), &project.output("index.html"))?;
    let overview = project.read("index.html")?;
    for link in [
        "href=\"website/index.html\">Harbour guide</a>",
        "href=\"specification/index.html\">Harbour specification</a>",
        "href=\"pdf/example-spec-pdf.pdf\"",
        "href=\"rdf/harbour.ttl\"",
    ] {
        assert!(overview.contains(link), "{link}: {overview}");
    }
    Ok(())
}

#[tokio::test]
async fn one_target_can_be_selected() -> Result<()> {
    let project = Project::new(&harbour::separate())?;
    let output = project.build(&["--target", "urn:example:spec"]).await?;
    passed(&output);
    is(
        &opened(&output),
        &project.output("specification/index.html"),
    )?;
    assert!(project.output("documentation.nq").is_file());
    assert!(!project.output("website").exists());
    assert!(!project.output("pdf").exists());

    let unknown = project.build(&["--target", "urn:example:unknown"]).await?;
    assert!(!unknown.status.success());
    let error = stderr(&unknown);
    assert!(
        error.contains("no target <urn:example:unknown> is declared") &&
            error.contains("<urn:example:site>"),
        "{error}"
    );
    Ok(())
}

#[tokio::test]
async fn selecting_a_target_needs_a_declared_project() -> Result<()> {
    let source = tempfile::tempdir()?;
    std::fs::write(source.path().join("README.md"), "# Harbour\n")?;
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--target", "urn:example:site"])
        .arg(source.path())
        .arg("--output")
        .arg(source.path().join("output"))
        .output()
        .await?;
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("declares none"),
        "{}",
        stderr(&output)
    );
    Ok(())
}

#[tokio::test]
async fn a_specification_from_an_ontology_is_part_of_its_website() -> Result<()>
{
    let project = Project::new(&harbour::hosted())?;
    let output = project.build(&[]).await?;
    passed(&output);
    is(
        &opened(&output),
        &project.output("site/index.html"),
    )?;
    assert!(project.output("site/spec/develop/index.html").is_file());
    assert!(!project.output("spec").exists());
    // One collection has one documentation graph.
    assert!(project.output("documentation.nq").is_file());

    let selected = project
        .build(&["--target", "urn:example:vocabulary"])
        .await?;
    passed(&selected);
    is(
        &opened(&selected),
        &project.output("site/index.html"),
    )?;
    Ok(())
}

#[tokio::test]
async fn two_targets_in_one_place_are_refused_before_building() -> Result<()> {
    for (definitions, expected) in [
        (
            harbour::separate().replace("\"specification\"", "\"website\""),
            "would both be published to website",
        ),
        (
            harbour::separate()
                .replace("\"specification\"", "\"website/spec\""),
            "<urn:example:site> ga:containsTarget <urn:example:spec>",
        ),
        // The website publishes the vocabulary beneath itself, where the
        // family specification declares to be.
        (
            harbour::hosted_beside("site/spec/develop"),
            "would both be published to site/spec/develop",
        ),
    ] {
        let project = Project::new(&definitions)?;
        let output = project.build(&[]).await?;
        assert!(!output.status.success());
        let error = stderr(&output).replace('\\', "/");
        assert!(error.contains(expected), "{expected}: {error}");
        assert!(!project.output("website").exists());
        assert!(!project.output("site").exists());
    }
    Ok(())
}

#[tokio::test]
async fn a_target_that_fails_is_reported_and_the_others_are_published()
-> Result<()> {
    let project = Project::new(&harbour::separate())?;
    harbour::break_family(&project.source())?;
    let output = project.build(&[]).await?;
    assert!(
        !output.status.success(),
        "the exit status shows it"
    );
    let error = stderr(&output);
    for expected in [
        "target <urn:example:spec> was not built: ",
        "target <urn:example:pdf> was not built: ",
        "2 of 4 targets could not be built",
    ] {
        assert!(error.contains(expected), "{expected}: {error}");
    }
    assert!(project.output("website/index.html").is_file());
    assert!(project.output("rdf/harbour.ttl").is_file());
    let overview = project.read("index.html")?;
    assert!(
        overview.contains("target &lt;urn:example:spec&gt; was not built"),
        "{overview}"
    );
    for policy in ["--strict", "--fail-fast"] {
        let project = Project::new(&harbour::separate())?;
        harbour::break_family(&project.source())?;
        let output = project.build(&[policy]).await?;
        assert!(!output.status.success());
        assert!(
            !project.output("website").exists(),
            "{policy} stops at the first target"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_failed_ontology_does_not_take_its_website_with_it() -> Result<()> {
    let project = Project::new(&format!(
        "{}<urn:example:project> ga:publicationUrl \
         <https://example.org/harbour/> .\n",
        harbour::hosted()
    ))?;
    std::fs::write(
        project.source().join("vocabulary.ttl"),
        "<urn:example:nothing> a <urn:example:Thing> .\n",
    )?;
    std::fs::write(
        project.source().join("guide.md"),
        "# Guide\n\nRead [the terms](spec/develop/index.html) and [the \
         tides](tides.html), or [the terms on the \
         web](https://example.org/harbour/spec/develop/).\n",
    )?;
    let output = project.build(&[]).await?;
    assert!(!output.status.success());
    let error = stderr(&output);
    let references = project.read("site/references.nq")?;
    for reason in [
        "spec/develop/index.html leads to the target \
         <urn:example:vocabulary>, which was not built",
        "tides.html does not exist in the repository",
    ] {
        assert!(
            references.contains(reason),
            "{reason}: {references}"
        );
    }
    assert!(
        error.contains("the link needs no change"),
        "{error}"
    );
    assert!(
        error.contains(
            "https://example.org/harbour/spec/develop/, which is an address \
             of this website, belongs to the target <urn:example:vocabulary>, \
             which was not built"
        ),
        "{error}"
    );
    assert!(
        error.contains("target <urn:example:vocabulary> was not built"),
        "{error}"
    );
    assert!(
        error.contains("1 of 2 targets could not be built"),
        "{error}"
    );
    assert!(project.output("site/index.html").is_file());
    assert!(!project.output("site/spec/develop/index.html").exists());
    let strict = project.build(&["--strict"]).await?;
    assert!(!strict.status.success());
    assert!(
        stderr(&strict)
            .contains("build the specification <urn:example:vocabulary>"),
        "{}",
        stderr(&strict)
    );
    Ok(())
}

/// The setting counts for the only target of a project too.
#[tokio::test]
async fn a_single_target_has_its_documentation_graph() -> Result<()> {
    let definitions = harbour::separate().replace(
        "ga:target <urn:example:site>, <urn:example:spec>, <urn:example:pdf>, \
         <urn:example:rdf> .",
        "ga:target <urn:example:spec> .",
    );
    let placed = |path: &str| {
        format!(
            "{definitions}\n<urn:example:spec> ga:documentationGraphPath \
             \"{path}\" .\n"
        )
    };
    let project = Project::new(&placed("graph/harbour.nq"))?;
    // The second build replaces the graph of the first.
    for _ in 0..2 {
        passed(&project.build(&[]).await?);
        assert_eq!(
            project.read("specification/graph/harbour.nq")?,
            project.read("documentation.nq")?
        );
    }
    Ok(())
}
