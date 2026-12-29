//! A repository with any file that GraphArch reads has a website.
use {
    anyhow::Result,
    std::{path::PathBuf, process::Output},
    tokio::process::Command,
};

const HOME: &str = "---\ntitle: Harbour\npermalink: /\n---\n# Harbour home\n";
const CLASS: &str = "<https://example.org/Quay> a \
                     <http://www.w3.org/2002/07/owl#Class> ; \
                     <http://www.w3.org/2000/01/rdf-schema#label> \"Quay\" .\n";

/// A made-up repository of a few files and what a build made of it.
struct Repository {
    name:   &'static str,
    root:   tempfile::TempDir,
    output: Output,
}

impl Repository {
    async fn build(name: &'static str, files: &[(&str, &str)]) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("harbour");
        std::fs::create_dir(&source)?;
        for (path, text) in files {
            let path = source.join(path);
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, text)?;
        }
        let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--verbose"])
            .arg(&source)
            .arg("--output")
            .arg(root.path().join("output"))
            .output()
            .await?;
        Ok(Self { name, root, output })
    }

    fn messages(&self) -> String {
        String::from_utf8_lossy(&self.output.stderr).into_owned()
    }

    fn page(&self, route: &str) -> PathBuf {
        self.root
            .path()
            .join("output/site")
            .join(route)
            .join("index.html")
    }

    /// The text of the first heading of the home page.
    fn home(&self) -> Result<String> {
        assert!(
            self.output.status.success(),
            "{}: {}",
            self.name,
            self.messages()
        );
        let page = std::fs::read_to_string(self.page(""))?;
        let heading = scraper::Selector::parse("h1").unwrap();
        Ok(scraper::Html::parse_document(&page)
            .select(&heading)
            .next()
            .map(|heading| heading.text().collect::<String>())
            .unwrap_or_default()
            .trim()
            .to_owned())
    }
}

#[tokio::test]
async fn a_project_home_page_needs_no_readme() -> Result<()> {
    for (name, files) in [
        ("home", vec![("pages/index.md", HOME)]),
        ("home and page", vec![
            ("pages/index.md", HOME),
            ("pages/quay.md", "# Quay\n"),
        ]),
        ("home and RDF", vec![
            ("pages/index.md", HOME),
            ("quay.ttl", CLASS),
        ]),
    ] {
        let repository = Repository::build(name, &files).await?;
        assert_eq!(repository.home()?, "Harbour home", "{name}");
        // Without documentation, no tab leads there.
        let page = std::fs::read_to_string(repository.page(""))?;
        assert!(
            !page.contains(">Documentation</a>"),
            "{name}: {page}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn one_file_is_enough_for_a_website() -> Result<()> {
    for (name, path, text, title) in [
        (
            "README",
            "README.md",
            "# Harbour docs\n",
            "Harbour docs",
        ),
        ("page", "docs/quay.md", "# Quay\n", "harbour"),
        // The title of a site is that of its only resource.
        ("class", "quay.ttl", CLASS, "Quay"),
        (
            "untyped resource",
            "quay.ttl",
            "<https://example.org/q> <https://example.org/p> \"Q\" .\n",
            "harbour",
        ),
        ("empty RDF", "quay.ttl", "\n", "harbour"),
        (
            "data",
            "quays.csv",
            "name,depth\nNorth,12\n",
            "harbour",
        ),
        ("licence", "LICENSE", "MIT License\n", "harbour"),
    ] {
        let repository = Repository::build(name, &[(path, text)]).await?;
        assert_eq!(repository.home()?, title, "{name}");
    }
    let code = Repository::build("code", &[
        (
            "Cargo.toml",
            "[package]\nname = \"harbour\"\nversion = \"0.1.0\"\nedition = \
             \"2024\"\n",
        ),
        (
            "src/lib.rs",
            "//! Quays.\n\n/// A quay.\npub struct Quay;\n",
        ),
    ])
    .await?;
    assert_eq!(code.home()?, "harbour");
    assert!(code.page("code").is_file());
    Ok(())
}

#[tokio::test]
async fn a_file_that_cannot_be_read_costs_only_itself() -> Result<()> {
    let repository = Repository::build("broken RDF", &[(
        "quay.ttl",
        "@prefix ex: <https://example.org/> .\r\nex:q a ex:Quay .\r\nex:q a \
         .\r\nex:r a ex:Quay .\r\n",
    )])
    .await?;
    assert_eq!(repository.home()?, "harbour");
    assert!(
        repository
            .messages()
            .contains("invalid-rdf-file-skipped: quay.ttl:3:"),
        "{}",
        repository.messages()
    );
    Ok(())
}

#[tokio::test]
async fn an_empty_repository_says_what_to_add() -> Result<()> {
    let repository = Repository::build("empty", &[]).await?;
    assert!(!repository.output.status.success());
    let messages = repository.messages();
    assert!(
        messages.contains("found nothing to document in"),
        "{messages}"
    );
    assert!(messages.contains("add a README.md"), "{messages}");
    Ok(())
}
