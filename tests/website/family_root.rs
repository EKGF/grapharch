//! A team in a large organization: its repositories name one of their own as
//! the root of their families. An offline build with a checkout of that root
//! has the menu and the row of the organization, as in the documentation.
use {
    super::family_menu::texts,
    anyhow::{Result, ensure},
    std::{
        path::{Path, PathBuf},
        process::Command,
    },
};

const PREFIXES: &str = "\
@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> \
                        .
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix \
                        dct: <http://purl.org/dc/terms/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> \
                        .
@prefix annotation: <https://ekgf.org/ontology/annotation#> \
                        .
";

const FAMILIES: &str = r#"
<urn:example:tools> a artgov:Family ; rdfs:label "Tools" ; annotation:sortKey "01" .
<https://github.com/example/root> a artgov:Repository ;
    artgov:inFamily <urn:example:tools> ; dct:title "The harbour" ;
    ga:memberRepository <https://github.com/example/tool> , <https://github.com/example/crane> ;
    ga:umbrella <urn:example:parent> .
<https://github.com/example/tool> artgov:inFamily <urn:example:tools> ;
    dct:title "Harbour tool" .
<https://github.com/example/crane> artgov:inFamily <urn:example:tools> ;
    dct:title "Crane" ; dct:description "Lifts and lowers." ;
    ga:publicationUrl <https://docs.example.org/crane/> .
<urn:example:parent> a ga:Umbrella ; dct:title "Harbour Board" ;
    ga:brandLogo <urn:example:brand> .
<urn:example:brand> a ga:BrandMark ; dct:title "Harbour Board" ;
    ga:wordmark "Harbour Board" ; ga:url "https://harbour.example/" ;
    ga:image "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=" .
"#;

const MEMBER: &str = "<https://github.com/example/tool> a artgov:Repository ;
    \
                      artgov:inFamily <urn:example:tools> ;
    ga:familiesRepository \
                      <https://github.com/example/root> .
";

/// Two checkouts beside each other, as in a CI job.
struct Checkouts(tempfile::TempDir);

impl Checkouts {
    fn new() -> Result<Self> {
        let checkouts = Self(tempfile::tempdir()?);
        checkouts.repository("tool", "grapharch.ttl", MEMBER)?;
        checkouts.repository("root", "families.ttl", FAMILIES)?;
        Ok(checkouts)
    }

    fn path(&self, name: &str) -> PathBuf { self.0.path().join(name) }

    fn repository(&self, name: &str, file: &str, text: &str) -> Result<()> {
        let path = self.path(name);
        std::fs::create_dir_all(path.join(".grapharch"))?;
        std::fs::write(path.join("README.md"), "# Start\n\nTie up.\n")?;
        std::fs::write(
            path.join(".grapharch").join(file),
            format!("{PREFIXES}{text}"),
        )?;
        let origin = format!("https://github.com/example/{name}.git");
        for arguments in [
            &["init", "-q", "--initial-branch=main"][..],
            &["add", "."],
            &["commit", "-q", "-m", "one"],
            &["remote", "add", "origin", &origin],
        ] {
            Self::finished(
                Command::new("git")
                    .args(["-c", "commit.gpgsign=false"])
                    .args(["-c", "user.name=A"])
                    .args(["-c", "user.email=a@example.org"])
                    .args(arguments)
                    .current_dir(&path),
            )?;
        }
        Ok(())
    }

    fn finished(command: &mut Command) -> Result<()> {
        let output = command.output()?;
        ensure!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }

    /// The start page and the quality issues of the website of `name`.
    fn built(
        &self,
        name: &str,
        checkout: Option<&Path>,
    ) -> Result<[scraper::Html; 2]> {
        let output = self.path("output").join(name);
        let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
        command
            .args(["build", "--offline", "--strict", "--output"])
            .arg(&output)
            .current_dir(self.path(name))
            .env("XDG_CACHE_HOME", self.path("cache"))
            .env("GRAPHARCH_CACHE_DIR", self.path("cache"));
        if let Some(checkout) = checkout {
            command.arg("--families-checkout").arg(checkout);
        }
        Self::finished(&mut command)?;
        let page = |route: &str| -> Result<scraper::Html> {
            Ok(scraper::Html::parse_document(
                &std::fs::read_to_string(output.join("site").join(route))?,
            ))
        };
        Ok([page("index.html")?, page("quality-issues.html")?])
    }
}

fn assert_menu(page: &scraper::Html, current: &str) {
    assert_eq!(
        texts(page, ".family-menu .family-repository-title"),
        ["Crane", "Harbour tool", "The harbour"]
    );
    assert_eq!(
        texts(
            page,
            ".family-menu [aria-current] .family-repository-title"
        ),
        [current]
    );
    assert_eq!(
        texts(page, "header .umbrella-bar .brand-identity"),
        ["Harbour Board"]
    );
}

/// None of the issues is about the menu or the row.
fn assert_no_issue(issues: &scraper::Html) {
    let issues = texts(issues, "main").concat();
    for absent in ["famil", "umbrella", "root repository"] {
        assert!(!issues.contains(absent), "{absent}: {issues}");
    }
}

#[test]
fn an_offline_build_with_a_checkout_of_the_root_has_the_menu_and_the_row()
-> Result<()> {
    let checkouts = Checkouts::new()?;
    // Relative to where the build runs, and absolute.
    for root in [PathBuf::from("../root"), checkouts.path("root")] {
        let [page, issues] = checkouts.built("tool", Some(&root))?;
        assert_menu(&page, "Harbour tool");
        assert_no_issue(&issues);
    }
    Ok(())
}

#[test]
fn the_root_itself_is_its_own_checkout() -> Result<()> {
    let checkouts = Checkouts::new()?;
    let [page, issues] = checkouts.built("root", Some(Path::new(".")))?;
    assert_menu(&page, "The harbour");
    assert_no_issue(&issues);
    Ok(())
}

#[test]
fn without_the_checkout_an_offline_build_passes_and_says_what_is_missing()
-> Result<()> {
    let checkouts = Checkouts::new()?;
    let [page, issues] = checkouts.built("tool", None)?;
    assert!(texts(&page, ".family-menu").is_empty());
    let issues = texts(&issues, "main").concat();
    assert!(issues.contains("--families-checkout"), "{issues}");
    Ok(())
}
