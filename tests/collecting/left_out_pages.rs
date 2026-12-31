//! A page that its collector cannot read costs a website that page and its
//! menu entries, and nothing else.
use {
    anyhow::Result,
    grapharch::{
        app::quick_build::BuildRequest,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::pdf_name::Edition,
    scraper::{Html, Selector},
    std::{collections::BTreeSet, path::Path},
};

/// A page whose figure has no caption, which its collector refuses.
const UNREADABLE: &str =
    "# Broken\n\n<figure markdown>\n\n![A](a.svg)\n\n</figure>\n";

/// A published website, and what its build stated.
struct Published {
    output: tempfile::TempDir,
    graph:  String,
}

impl Published {
    /// Build the project of `files`.
    async fn build(files: &[(&str, &str)]) -> Result<Self> {
        let source = tempfile::tempdir()?;
        let output = tempfile::tempdir()?;
        for (path, text) in files {
            let path = source.path().join(path);
            async_fs_io::ensure_dir(path.parent().expect("a file")).await?;
            async_fs_io::write_bytes(&path, text.as_bytes()).await?;
        }
        let (dataset, plan) = BuildRequest {
            source:  source.path().to_owned(),
            output:  Some(output.path().to_owned()),
            options: grapharch::app::quick_build::BuildOptions::offline(),
        }
        .collect()
        .await?;
        let archive = output.path().join("graph.nq");
        dataset.export(archive.clone()).await?;
        let graph = tokio::fs::read_to_string(archive).await?;
        source.close()?;
        let PublishOutcome::Published(site) = Publisher::new(dataset)
            .with_edition(Edition::Default)
            .render(&plan, &output.path().join("published"))
            .await?
        else {
            panic!("superseded")
        };
        async_fs_io::rename(
            site.directory.as_path(),
            output.path().join("site"),
        )
        .await?;
        Ok(Self { output, graph })
    }

    fn has(&self, path: &str) -> bool { self.file(path).is_file() }

    fn file(&self, path: &str) -> std::path::PathBuf {
        self.output.path().join("site").join(Path::new(path))
    }

    /// The names in the menus of the page `path`.
    async fn menu(&self, path: &str) -> Result<BTreeSet<String>> {
        let html = tokio::fs::read_to_string(self.file(path)).await?;
        let names = Html::parse_document(&html)
            .select(&Selector::parse("nav a, nav summary, nav span").unwrap())
            .map(|link| link.text().collect::<String>().trim().to_owned())
            .collect();
        Ok(names)
    }

    /// Whether an issue says that the menu leaves out `path`.
    fn reports(&self, path: &str) -> bool {
        self.graph.lines().any(|line| {
            line.contains("resultMessage") &&
                line.contains(&format!("the menu leaves out {path}"))
        })
    }
}

const NAV: &str = "site_name: Quay\nnav:\n  - Home: index.md\n  - Berths: \
                   berths.md\n  - Tides:\n    - High: tides/high.md\n  - \
                   Cranes: cranes.md\n";

#[tokio::test]
async fn a_menu_goes_on_without_the_pages_that_are_left_out() -> Result<()> {
    let site = Published::build(&[
        ("mkdocs.yml", NAV),
        ("docs/index.md", "# Quay\n\nThe quay.\n"),
        ("docs/berths.md", UNREADABLE),
        ("docs/tides/high.md", UNREADABLE),
        ("docs/cranes.md", "# Cranes\n\nThe cranes.\n"),
    ])
    .await?;
    assert!(site.graph.contains("This source is left out"));
    assert!(site.has("index.html") && site.has("cranes/index.html"));
    assert!(!site.has("berths/index.html"));
    let menu = site.menu("cranes/index.html").await?;
    assert!(menu.contains("Cranes"), "{menu:?}");
    // A section without pages goes with its last page.
    for name in ["Berths", "Tides", "High"] {
        assert!(!menu.contains(name), "{name}: {menu:?}");
    }
    assert!(site.reports("berths.md") && site.reports("tides/high.md"));
    assert!(!site.reports("cranes.md"));
    Ok(())
}

/// Every website has a home page. One that lists the other pages takes the
/// place of one that is left out, also in the menu.
#[tokio::test]
async fn a_list_of_the_pages_takes_the_place_of_the_home_page() -> Result<()> {
    for configuration in ["site_name: Quay\n", NAV] {
        let site = Published::build(&[
            ("mkdocs.yml", configuration),
            ("docs/index.md", UNREADABLE),
            ("docs/berths.md", "# Berths\n\nThe berths.\n"),
            ("docs/tides/high.md", "# High\n\nHigh tide.\n"),
            ("docs/cranes.md", "# Cranes\n\nThe cranes.\n"),
        ])
        .await?;
        assert!(site.graph.contains("This source is left out"));
        assert!(!site.reports("index.md"), "{configuration}");
        let html = tokio::fs::read_to_string(site.file("index.html")).await?;
        let home = Html::parse_document(&html);
        for (selector, expected) in [
            ("main h1", "Quay"),
            ("main li a[href='berths/']", "Berths"),
            ("main li a[href='tides/high/']", "High"),
        ] {
            assert!(
                home.select(&Selector::parse(selector).unwrap())
                    .any(|found| {
                        found.text().collect::<String>().trim() == expected
                    }),
                "{configuration}{selector}: {html}"
            );
        }
        let menu = site.menu("berths/index.html").await?;
        assert!(menu.contains("Cranes"), "{configuration}{menu:?}");
        assert_eq!(
            menu.contains("Home"),
            configuration == NAV,
            "{menu:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_website_whose_only_page_is_left_out_is_still_built() -> Result<()> {
    for configuration in [
        "site_name: Quay\n",
        "site_name: Quay\nnav:\n  - Home: index.md\n",
    ] {
        let site = Published::build(&[
            ("mkdocs.yml", configuration),
            ("docs/index.md", UNREADABLE),
        ])
        .await?;
        assert!(site.graph.contains("This source is left out"));
        assert!(site.has("index.html"), "{configuration}");
    }
    Ok(())
}

/// The menu of folders goes on too, with the name of a folder whose own page
/// is left out.
#[tokio::test]
async fn a_menu_of_folders_goes_on_without_the_pages_that_are_left_out()
-> Result<()> {
    let site = Published::build(&[
        ("mkdocs.yml", "site_name: Quay\n"),
        ("docs/index.md", "# Quay\n\nThe quay.\n"),
        ("docs/berths.md", UNREADABLE),
        ("docs/tides/index.md", UNREADABLE),
        ("docs/tides/high.md", "# High\n\nHigh tide.\n"),
    ])
    .await?;
    assert!(site.reports("berths.md") && site.reports("tides/index.md"));
    let menu = site.menu("tides/high/index.html").await?;
    assert!(menu.contains("High"), "{menu:?}");
    assert!(!menu.contains("Berths"), "{menu:?}");
    assert!(
        menu.iter().any(|name| name.eq_ignore_ascii_case("tides")),
        "{menu:?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_menu_entry_for_a_file_that_does_not_exist_ends_the_build()
-> Result<()> {
    let error = Published::build(&[
        ("mkdocs.yml", NAV),
        ("docs/index.md", "# Quay\n"),
        ("docs/berths.md", UNREADABLE),
        ("docs/cranes.md", "# Cranes\n"),
    ])
    .await
    .err()
    .expect("a mistake in the configuration ends the build");
    let error = format!("{error:#}");
    assert!(
        error.contains("nav destination tides/high.md"),
        "{error}"
    );
    Ok(())
}
