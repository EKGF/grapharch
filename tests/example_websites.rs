//! An example with a website of its own does not take the home page of the
//! website of the repository.
use {anyhow::Result, std::path::PathBuf};

const EXAMPLE_HOME: &str = "---\ntitle: Pier example\npermalink: \
                            /\nredirect_from: /jetty/\n---\n# Pier\n\nSee \
                            [the ropes](ropes.md).\n";
const EXAMPLE_PAGE: &str =
    "---\ntitle: Ropes\npermalink: /ropes/\n---\n# Ropes\n";

/// The website of a small harbour's repository, built with `--strict`.
struct Harbour(tempfile::TempDir);

impl Harbour {
    async fn build(files: &[(&str, &str)]) -> Result<Self> {
        let site = Self::write(files).await?;
        site.publish("").await?;
        Ok(site)
    }

    async fn write(files: &[(&str, &str)]) -> Result<Self> {
        let root = tempfile::tempdir()?;
        for (path, text) in files {
            let path = root.path().join("source").join(path);
            tokio::fs::create_dir_all(path.parent().unwrap()).await?;
            tokio::fs::write(path, text).await?;
        }
        Ok(Self(root))
    }

    /// Make `folder` a Git repository with a commit of its files.
    async fn commit(&self, folder: &str) -> Result<()> {
        for arguments in [&["init", "-q", "-b", "main"][..], &["add", "."], &[
            "-c",
            "user.name=Harbour",
            "-c",
            "user.email=harbour@example.org",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "Pier",
        ]] {
            let status = tokio::process::Command::new("git")
                .arg("-C")
                .arg(self.0.path().join("source").join(folder))
                .args(arguments)
                .status()
                .await?;
            assert!(status.success(), "git {arguments:?}");
        }
        Ok(())
    }

    /// Build the website of `folder` in the source directory.
    async fn publish(&self, folder: &str) -> Result<()> {
        let output =
            tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
                .args(["build", "--offline", "--strict", "--verbose"])
                .arg("--output")
                .arg(self.0.path().join("output"))
                .arg(self.0.path().join("source").join(folder))
                .output()
                .await?;
        let messages = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{messages}");
        assert!(
            !messages.contains("page-address-claimed"),
            "{messages}"
        );
        Ok(())
    }

    fn file(&self, address: &str) -> PathBuf {
        self.0
            .path()
            .join("output/site")
            .join(address)
            .join("index.html")
    }

    async fn title(&self, address: &str) -> Result<String> {
        let page = tokio::fs::read_to_string(self.file(address)).await?;
        let heading = scraper::Selector::parse("title").unwrap();
        Ok(scraper::Html::parse_document(&page)
            .select(&heading)
            .flat_map(|title| title.text())
            .collect())
    }
}

#[tokio::test]
async fn an_example_leaves_the_home_page_to_the_readme() -> Result<()> {
    let site = Harbour::build(&[
        ("README.md", "# Harbour\n\nShips call here.\n"),
        ("examples/pier/README.md", "# About the pier\n"),
        ("examples/pier/content/index.md", EXAMPLE_HOME),
        ("examples/pier/content/ropes.md", EXAMPLE_PAGE),
    ])
    .await?;
    assert!(site.title("").await?.contains("Harbour"));
    assert!(!site.file("readme").exists());
    for (address, title) in [
        ("examples/pier", "About the pier"),
        ("examples/pier/content", "Pier example"),
        ("examples/pier/content/ropes", "Ropes"),
    ] {
        assert!(
            site.title(address).await?.contains(title),
            "{address}"
        );
    }
    assert!(!site.file("ropes").exists());
    assert!(!site.file("jetty").exists());
    let example =
        tokio::fs::read_to_string(site.file("examples/pier/content")).await?;
    assert!(
        example.contains("/examples/pier/content/ropes/\">the ropes</a>"),
        "{example}"
    );
    Ok(())
}

#[tokio::test]
async fn the_home_page_of_the_project_stays() -> Result<()> {
    // Its subject has the form of those of the pages that GraphArch makes.
    let site = Harbour::build(&[
        ("README.md", "# Repository\n"),
        (
            "docs/index.md",
            "---\ntitle: Harbour guide\npermalink: /\ngrapharch:\n  subject: \
             urn:grapharch:docs:home\n---\n# Guide\n",
        ),
        ("examples/pier/content/index.md", EXAMPLE_HOME),
        ("examples/pier/content/ropes.md", EXAMPLE_PAGE),
    ])
    .await?;
    assert!(site.title("").await?.contains("Harbour guide"));
    assert!(site.title("readme").await?.contains("Repository"));
    assert!(!site.file("index-2").exists());
    Ok(())
}

#[tokio::test]
async fn an_example_does_not_name_the_website() -> Result<()> {
    let named = |title: &str| {
        format!(
            "---\ntitle: Home\npermalink: /\ngrapharch:\n  site:\n    title: \
             {title}\n---\n# Home\n"
        )
    };
    let site = Harbour::build(&[
        ("docs/index.md", &named("The harbour")),
        ("examples/pier/index.md", &named("The pier")),
    ])
    .await?;
    assert!(site.title("").await?.contains("The harbour"));
    Ok(())
}

#[tokio::test]
async fn a_repository_or_settings_make_a_project() -> Result<()> {
    let site = Harbour::write(&[
        ("README.md", "# Harbour\n"),
        ("shared/pier/web/index.md", EXAMPLE_HOME),
        ("shared/pier/web/ropes.md", EXAMPLE_PAGE),
        (
            "tools/crane/.grapharch/grapharch.ttl",
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n[] a \
             ga:SiteOverlay .\n",
        ),
        (
            "tools/crane/index.md",
            "---\ntitle: Crane\npermalink: /\n---\n# Crane\n",
        ),
    ])
    .await?;
    site.commit("shared/pier").await?;
    site.publish("").await?;
    assert!(site.title("").await?.contains("Harbour"));
    assert!(site.title("shared/pier/web").await?.contains("Pier"));
    assert!(site.title("tools/crane").await?.contains("Crane"));
    Ok(())
}

#[tokio::test]
async fn examples_without_a_website_keep_their_addresses() -> Result<()> {
    let site = Harbour::build(&[
        ("README.md", "# Harbour\n"),
        ("examples/pier/ropes.md", EXAMPLE_PAGE),
    ])
    .await?;
    assert!(site.title("ropes").await?.contains("Ropes"));
    Ok(())
}

#[tokio::test]
async fn an_example_that_is_built_itself_has_its_addresses() -> Result<()> {
    let site = Harbour::build(&[
        ("examples/pier/content/index.md", EXAMPLE_HOME),
        ("examples/pier/content/ropes.md", EXAMPLE_PAGE),
    ])
    .await?;
    tokio::fs::remove_dir_all(site.0.path().join("output")).await?;
    site.publish("examples/pier").await?;
    assert!(site.title("").await?.contains("Pier example"));
    assert!(site.title("ropes").await?.contains("Ropes"));
    Ok(())
}
