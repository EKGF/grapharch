//! The folder of a project home page may have any number of pages.
use {anyhow::Result, std::path::PathBuf, tokio::process::Command};

/// A made-up website whose home page has `quays` other pages in its folder.
struct Harbour {
    root:     tempfile::TempDir,
    messages: String,
}

impl Harbour {
    async fn build(quays: usize) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let pages = root.path().join("source/pages");
        std::fs::create_dir_all(&pages)?;
        std::fs::write(
            pages.join("index.md"),
            "---\ntitle: Harbour\npermalink: /\n---\n# Harbour\n",
        )?;
        std::fs::write(
            root.path().join("source/README.md"),
            "# Harbour documentation\n",
        )?;
        for quay in 1..=quays {
            std::fs::write(
                pages.join(format!("quay-{quay}.md")),
                format!(
                    "---\ntitle: Quay {quay}\nnav_order: {quay}\n---\n# Quay \
                     {quay}\n"
                ),
            )?;
        }
        let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--verbose"])
            .arg(root.path().join("source"))
            .arg("--output")
            .arg(root.path().join("output"))
            .output()
            .await?;
        let messages = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{messages}");
        Ok(Self { root, messages })
    }

    fn site(&self) -> PathBuf { self.root.path().join("output/site") }

    /// The titles in the header of the home page, in order.
    fn header(&self) -> Result<Vec<String>> {
        Ok(self
            .menu()?
            .into_iter()
            .filter(|title| title.starts_with("Quay "))
            .collect())
    }

    /// Every title in the menu of the home page, in order.
    fn menu(&self) -> Result<Vec<String>> {
        let home = std::fs::read_to_string(self.site().join("index.html"))?;
        // A site without other project pages has only the chapter tabs.
        let links = scraper::Selector::parse(
            ".primary-navigation a, .repository-tabs a",
        )
        .unwrap();
        Ok(scraper::Html::parse_document(&home)
            .select(&links)
            .map(|link| link.text().collect::<String>().trim().to_owned())
            .collect())
    }

    fn publishes(&self, quay: usize) -> bool {
        self.site()
            .join(format!("pages/quay-{quay}/index.html"))
            .is_file()
    }
}

#[tokio::test]
async fn the_header_lists_every_page_of_the_folder() -> Result<()> {
    let harbour = Harbour::build(40).await?;
    let expected: Vec<_> =
        (1..=40).map(|quay| format!("Quay {quay}")).collect();
    assert_eq!(harbour.header()?, expected);
    assert!(harbour.publishes(40));
    assert!(
        !harbour.messages.contains("project-pages-not-in-header"),
        "{}",
        harbour.messages
    );
    Ok(())
}

#[tokio::test]
async fn pages_that_the_header_has_no_room_for_are_published() -> Result<()> {
    let harbour = Harbour::build(520).await?;
    // The home page takes none of the 512 places.
    let header = harbour.header()?;
    assert_eq!(header.len(), 512);
    assert_eq!(
        header.last().map(String::as_str),
        Some("Quay 512")
    );
    assert!((1..=520).all(|quay| harbour.publishes(quay)));
    assert!(
        harbour.messages.contains(
            "project-pages-not-in-header: pages: the header lists the first \
             512 of the 520 other pages"
        ),
        "{}",
        harbour.messages
    );
    Ok(())
}

#[tokio::test]
async fn the_menu_does_not_repeat_the_home_page() -> Result<()> {
    for quays in [0, 2] {
        let harbour = Harbour::build(quays).await?;
        let menu = harbour.menu()?;
        assert!(
            !menu.iter().any(|title| title == "Harbour"),
            "{menu:?}"
        );
        assert!(
            menu.iter().any(|title| title == "Documentation"),
            "{menu:?}"
        );
    }
    Ok(())
}
