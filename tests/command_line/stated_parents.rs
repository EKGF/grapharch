//! A page that names its parent in its front matter, with a title that does
//! not lead to exactly one page: the page is published and the mistake is
//! reported.
use {anyhow::Result, scraper::Html, std::path::PathBuf};

struct Site {
    root:     tempfile::TempDir,
    messages: String,
}

impl Site {
    /// Build a website, which `--strict` must not refuse.
    async fn build(files: &[(&str, &str)]) -> Result<Self> {
        let root = tempfile::tempdir()?;
        for (path, text) in files {
            let path = root.path().join("source").join(path);
            tokio::fs::create_dir_all(path.parent().unwrap()).await?;
            tokio::fs::write(path, text).await?;
        }
        let output =
            tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
                .args(["build", "--offline", "--strict", "--output"])
                .arg(root.path().join("output"))
                .arg(root.path().join("source"))
                .output()
                .await?;
        let messages = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{messages}");
        Ok(Self { root, messages })
    }

    fn file(&self, address: &str) -> PathBuf {
        self.root
            .path()
            .join("output/site")
            .join(address)
            .join("index.html")
    }

    /// The titles above the page at `address`, from its breadcrumbs.
    async fn above(&self, address: &str) -> Result<Vec<String>> {
        let html = tokio::fs::read_to_string(self.file(address)).await?;
        let links = scraper::Selector::parse(".breadcrumbs a").unwrap();
        Ok(Html::parse_document(&html)
            .select(&links)
            .map(|link| link.text().collect::<String>().trim().to_owned())
            .collect())
    }

    fn reports(&self, message: &str) {
        assert!(
            self.messages.contains(message),
            "{message}: {}",
            self.messages
        );
    }
}

fn page(title: &str, parent: &str) -> String {
    format!("---\ntitle: {title}\nparent: {parent}\n---\n# {title}\n\nText.\n")
}

#[tokio::test]
async fn a_parent_is_found_apart_from_its_case_or_reported() -> Result<()> {
    let known = page("Rope", "Mooring");
    let case = page("Chain", "mooring");
    let missing = page("Crane", "Lifting");
    let several = page("Buoy", "Signals");
    let site = Site::build(&[
        ("README.md", "# Harbour\n"),
        ("mooring.md", "# Mooring\n"),
        ("signals.md", "# Signals\n"),
        (
            "lights.md",
            "---\ntitle: Signals\n---\n# Lights\n",
        ),
        ("rope.md", &known),
        ("chain.md", &case),
        ("crane.md", &missing),
        ("buoy.md", &several),
    ])
    .await?;
    for (address, parent) in [
        ("rope", Some("Mooring")),
        ("chain", Some("Mooring")),
        ("crane", None),
        ("buoy", None),
    ] {
        let above = site.above(address).await?;
        for title in ["Mooring", "Signals"] {
            assert_eq!(
                above.iter().any(|link| link == title),
                parent == Some(title),
                "{address}: {above:?}"
            );
        }
    }
    site.reports(
        "chain.md names the parent \"mooring\", but the title of the page is \
         \"Mooring\"",
    );
    site.reports(
        "crane.md names the parent \"Lifting\", but no page has that title",
    );
    site.reports(
        "buoy.md names the parent \"Signals\", but several pages have that \
         title: lights.md, signals.md",
    );
    assert!(
        !site.messages.contains("rope.md"),
        "{}",
        site.messages
    );
    Ok(())
}

#[tokio::test]
async fn a_page_beneath_itself_keeps_its_place() -> Result<()> {
    let own = page("Quay", "Quay");
    let first = page("North", "South");
    let second = page("South", "North");
    let site = Site::build(&[
        ("README.md", "# Harbour\n"),
        ("quay.md", &own),
        ("north.md", &first),
        ("south.md", &second),
    ])
    .await?;
    site.reports("quay.md names the parent \"Quay\"");
    site.reports("but that page is beneath the page itself");
    for address in ["quay", "north", "south"] {
        assert!(site.file(address).is_file(), "{address}");
    }
    // One of the two is beneath the other.
    let north = site.above("north").await?;
    let south = site.above("south").await?;
    assert_ne!(
        north.iter().any(|link| link == "South"),
        south.iter().any(|link| link == "North"),
        "{north:?} {south:?}"
    );
    Ok(())
}
