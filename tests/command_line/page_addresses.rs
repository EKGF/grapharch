//! Two files of a website with the same address: one is published, the other
//! is reported, and the rest of the website stays as it is.
use {
    anyhow::Result,
    std::{path::PathBuf, process::Output},
};

/// The files of a small harbour's website, and what a build makes of them.
struct Harbour {
    root:   tempfile::TempDir,
    output: Output,
}

impl Harbour {
    async fn build(files: &[(&str, &str)], strict: bool) -> Result<Self> {
        let root = tempfile::tempdir()?;
        for (path, text) in files {
            let path = root.path().join("source").join(path);
            tokio::fs::create_dir_all(path.parent().unwrap()).await?;
            tokio::fs::write(path, text).await?;
        }
        let mut command =
            tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"));
        command.args(["build", "--offline"]);
        if strict {
            command.arg("--strict");
        }
        let output = command
            .arg("--verbose")
            .arg("--output")
            .arg(root.path().join("output"))
            .arg(root.path().join("source"))
            .output()
            .await?;
        Ok(Self { root, output })
    }

    /// Build without `--strict`, which publishes the website.
    async fn publish(files: &[(&str, &str)]) -> Result<Self> {
        let harbour = Self::build(files, false).await?;
        assert!(
            harbour.output.status.success(),
            "{}",
            harbour.messages()
        );
        Ok(harbour)
    }

    fn messages(&self) -> String {
        String::from_utf8_lossy(&self.output.stderr).into_owned()
    }

    fn page_file(&self, address: &str) -> PathBuf {
        self.root
            .path()
            .join("output/site")
            .join(address)
            .join("index.html")
    }

    async fn page(&self, address: &str) -> Result<String> {
        Ok(tokio::fs::read_to_string(self.page_file(address)).await?)
    }

    fn reports(&self, dropped: &str, kept: &str) {
        let expected = format!(
            "{dropped} is not published, because {kept} has the same address"
        );
        let messages = self.messages();
        assert!(messages.contains(&expected), "{messages}");
        assert!(messages.contains("page-address-claimed"));
    }
}

#[tokio::test]
async fn one_of_the_files_with_an_address_is_published() -> Result<()> {
    let files = [
        (
            "README.md",
            "# Harbour\n\n[Quay](docs/quay.md), [the \
             other](docs/quay/index.md), [crane](docs/crane/README.md).\n",
        ),
        ("docs/quay.md", "# Quay\n\nThe page.\n"),
        ("docs/quay.mdx", "# Quay\n\nThe MDX page.\n"),
        ("docs/quay/index.md", "# Quay\n\nThe folder.\n"),
        ("docs/quay/north.md", "# North side\n"),
        // Some file systems hold no two such names in one folder.
        ("docs/Crane.md", "# Crane\n"),
        ("docs/crane/README.md", "# Crane\n"),
        ("docs/crane/index.md", "# Cranes\n"),
        (
            "docs/mooring.md",
            "---\npermalink: /ropes/\n---\n# Mooring\n",
        ),
        ("ropes.md", "# Ropes\n"),
    ];
    let site = Harbour::publish(&files).await?;
    site.reports("docs/quay.mdx", "docs/quay.md");
    site.reports("docs/quay/index.md", "docs/quay.md");
    site.reports("docs/crane/README.md", "docs/Crane.md");
    site.reports("docs/crane/index.md", "docs/Crane.md");
    site.reports("ropes.md", "docs/mooring.md");
    assert!(
        site.messages()
            .contains("apart from upper and lower case: /docs/Crane/")
    );
    assert!(site.page("docs/quay").await?.contains("The page."));
    assert!(site.page("ropes").await?.contains("Mooring"));
    // The page that took the address is the parent of the folder's pages.
    assert!(
        site.page("docs/quay/north")
            .await?
            .contains("href=\"../../../docs/quay/\"")
    );
    // A link leads to the published page when it is for that page, or for a
    // copy of it. Another link is reported.
    let home = site.page("").await?;
    assert!(
        home.contains("<a href=\"docs/quay/\">Quay</a>"),
        "{home}"
    );
    assert!(home.contains("<a href=\"docs/Crane/\">crane</a>"));
    assert!(!home.contains(">the other</a>"));
    assert!(
        site.messages()
            .contains("unresolved documentation link docs/quay/index.md"),
        "{}",
        site.messages()
    );
    let strict = Harbour::build(&files, true).await?;
    assert!(!strict.output.status.success());
    strict.reports("ropes.md", "docs/mooring.md");
    Ok(())
}

#[tokio::test]
async fn several_home_pages_leave_one() -> Result<()> {
    let site = Harbour::publish(&[
        ("README.md", "# Harbour\n"),
        (
            "site/arrive.md",
            "---\npermalink: /\n---\n# Arrive\n",
        ),
        (
            "site/depart.md",
            "---\npermalink: /\n---\n# Depart\n",
        ),
        ("site/tides.md", "# Tides\n"),
        ("site/tides/index.md", "# Tide tables\n"),
    ])
    .await?;
    site.reports("site/depart.md", "site/arrive.md");
    site.reports("site/tides/index.md", "site/tides.md");
    let home = site.page("").await?;
    assert!(home.contains("Arrive"));
    assert!(
        !home.contains("Depart") && !home.contains("Tide tables"),
        "{home}"
    );
    assert!(site.page("readme").await?.contains("Harbour"));

    let site = Harbour::publish(&[
        ("README.md", "# Repository\n"),
        ("index.md", "# Website\n"),
    ])
    .await?;
    site.reports("README.md", "index.md");
    assert!(site.page("").await?.contains("Website"));
    Ok(())
}

#[tokio::test]
async fn a_generated_page_moves_for_an_authored_one() -> Result<()> {
    let files = [
        (
            "README.md",
            "# Harbour\n\n[Mine](data/index.md)\n",
        ),
        ("data/index.md", "# Written data\n"),
        ("data-2.md", "# Second\n"),
        ("data/tides.csv", "hour,level\n1,2\n"),
        ("adrs.md", "# Written decisions\n"),
        (
            "docs/adr/0001-quay.md",
            "# 1. Build a quay\n\n## Status\n\nAccepted\n",
        ),
    ];
    let site = Harbour::publish(&files).await?;
    let messages = site.messages();
    for moved in [
        "the generated page \"Data\" is published at /data-3/, because \
         data/index.md has its address: /data/",
        "the generated page \"ADRs\" is published at /adrs-2/, because \
         adrs.md has its address: /adrs/",
    ] {
        assert!(messages.contains(moved), "{messages}");
    }
    assert!(site.page("data").await?.contains("Written data"));
    assert!(site.page("adrs").await?.contains("Written decisions"));
    assert!(site.page("adrs-2").await?.contains("Build a quay"));
    // The menu leads to the generated page, and a link to the file.
    let home = site.page("").await?;
    assert!(
        home.contains("<a href=\"data-3/\">Data</a>"),
        "{home}"
    );
    assert!(
        home.contains("<a href=\"data/\">Mine</a>"),
        "{home}"
    );
    let datasets = site.page("data/datasets").await?;
    assert!(
        datasets.contains("href=\"../../data-3/\""),
        "{datasets}"
    );
    // Nothing is lost, so a strict build passes.
    let strict = Harbour::build(&files, true).await?;
    assert!(
        strict.output.status.success(),
        "{}",
        strict.messages()
    );
    Ok(())
}

#[tokio::test]
async fn the_repository_chapter_moves_as_a_whole() -> Result<()> {
    for (file, address, title) in [
        ("repository.md", "repository", "Repository"),
        (
            "Repository/Packages.md",
            "Repository/Packages",
            "Packages & downloads",
        ),
    ] {
        let files = [
            ("README.md", "# Harbour\n\n## License\n\nMIT\n"),
            (
                "CONTRIBUTING.md",
                "# Contributing\n\nBring rope.\n",
            ),
            (file, "# Written page\n"),
        ];
        let site = Harbour::build(&files, true).await?;
        let messages = site.messages();
        assert!(site.output.status.success(), "{messages}");
        assert!(
            messages.contains(&format!(
                "the generated page {title:?} is published at /repository-2/"
            )),
            "{messages}"
        );
        assert!(messages.contains(file), "{messages}");
        assert!(site.page(address).await?.contains("Written page"));
        // The menu, the overview, the search index and the topics follow.
        let home = site.page("").await?;
        assert!(home.contains("repository-2/\""), "{home}");
        let overview = site.page("repository-2").await?;
        assert!(
            overview.contains("href=\"../repository-2/licensing/\""),
            "{overview}"
        );
        let index = tokio::fs::read_to_string(
            site.root.path().join("output/site/search-index.json"),
        )
        .await?;
        assert!(
            index.contains("repository-2/licensing/"),
            "{index}"
        );
        assert!(
            !index.contains("\"repository/licensing/"),
            "{index}"
        );
        assert!(
            site.page("repository-2/contributing")
                .await?
                .contains("Bring rope.")
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_page_at_the_address_of_a_file_is_left_out() -> Result<()> {
    let reserved = [
        "style.css.md",
        "Search.js.md",
        "404.html.md",
        "index.html.md",
        "quay/index.html/north.md",
        "quality-issues-data.html.md",
        "social-cards.md",
        "grapharch-parts.md",
        "data/ontologies/ship/ship.ttl.md",
    ];
    let mut files = vec![
        ("README.md", "# Harbour\n"),
        (
            "ship.ttl",
            "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: \
             <http://www.w3.org/2000/01/rdf-schema#> .\n\
             <https://example.org/ship> a owl:Ontology ; rdfs:label \
             \"Ship\"@en .\n<https://example.org/ship#Hull> a owl:Class ; \
             rdfs:label \"Hull\"@en ; rdfs:isDefinedBy \
             <https://example.org/ship> .\n",
        ),
        ("node.js.md", "# Node\n"),
    ];
    files.extend(reserved.map(|path| (path, "# Left out\n")));
    let site = Harbour::publish(&files).await?;
    let messages = site.messages();
    for path in reserved {
        assert!(
            messages.contains(&format!(
                "{path} is not published, because the website has a file of \
                 its own"
            )),
            "{path}: {messages}"
        );
    }
    assert!(site.page("node.js").await?.contains("Node"));
    let output = site.root.path().join("output/site");
    assert!(output.join("data/ontologies/ship/ship.ttl").is_file());
    assert!(!Harbour::build(&files, true).await?.output.status.success());
    Ok(())
}

#[tokio::test]
async fn an_authored_pdf_and_that_of_the_website_are_both_published()
-> Result<()> {
    let files = [
        (
            "README.md",
            "# Harbour\n\nThe [chart](harbour.pdf) of the port.\n",
        ),
        ("harbour.pdf", "%PDF-1.4\n% drawn by hand\n"),
    ];
    let site = Harbour::publish(&files).await?;
    let folder = site.root.path().join("output/site");
    let chart = tokio::fs::read(folder.join("downloads/harbour.pdf")).await?;
    assert_eq!(chart, files[1].1.as_bytes());
    let whole = tokio::fs::read(folder.join("harbour.pdf")).await?;
    assert_ne!(whole, chart);
    let home = site.page("").await?;
    for link in ["href=\"harbour.pdf\"", "href=\"downloads/harbour.pdf\""] {
        assert!(home.contains(link), "{home}");
    }
    Ok(())
}

#[tokio::test]
async fn a_tab_gives_way_to_the_repository_chapter() -> Result<()> {
    let files = [
        (
            "README.md",
            "# Harbour\n\n=== \"Repository\"\n\n    Clone it.\n\n=== \
             \"Port\"\n\n    Sail in.\n\n## License\n\nMIT\n",
        ),
        (
            "CONTRIBUTING.md",
            "# Contributing\n\nBring rope.\n",
        ),
    ];
    let site = Harbour::publish(&files).await?;
    let messages = site.messages();
    assert!(
        messages.contains(
            "the tabs of README.md have no addresses of their own, because \
             the Repository chapter has one of them: /repository/"
        ),
        "{messages}"
    );
    let home = site.page("").await?;
    assert!(home.contains("Clone it.") && home.contains("Sail in."));
    assert!(!site.page_file("port").exists());
    assert!(
        site.page("repository/contributing")
            .await?
            .contains("Bring rope.")
    );
    Ok(())
}

#[tokio::test]
async fn the_pdf_gives_way_to_a_page() -> Result<()> {
    let files = [
        ("README.md", "# Harbour\n"),
        ("harbour.pdf.md", "# About the PDF\n"),
    ];
    let site = Harbour::build(&files, true).await?;
    assert!(
        site.output.status.success(),
        "{}",
        site.messages()
    );
    assert!(site.page("harbour.pdf").await?.contains("About the PDF"));
    assert!(site.page("").await?.contains("href=\"harbour-2.pdf\""));
    let pdf = site.root.path().join("output/site/harbour-2.pdf");
    assert!(pdf.is_file(), "{}", site.messages());
    Ok(())
}

#[tokio::test]
async fn tabs_and_former_addresses_give_way_to_pages() -> Result<()> {
    let site =
        Harbour::publish(
            &[
                (
                    "README.md",
                    "# Harbour\n\n[Rope](mooring.md#rope), \
                     [chains](mooring/chain.md)\n",
                ),
                (
                    "mooring.md",
                    "---\naliases: [/repository/, /style.css/more/]\n---\n# \
                     Mooring\n\n=== \"Rope\"\n\n    Tie it.\n\n=== \
                     \"Chain\"\n\n    Lock it.\n",
                ),
                ("mooring/chain.md", "# Chains\n"),
            ],
        )
        .await?;
    let messages = site.messages();
    for expected in [
        "the tabs of mooring.md have no addresses of their own, because \
         mooring/chain.md has one of them: /mooring/chain/",
        "the address /repository/ does not redirect to mooring.md",
        "the address /style.css/more/ does not redirect to mooring.md",
    ] {
        assert!(messages.contains(expected), "{messages}");
    }
    let page = site.page("mooring").await?;
    assert!(page.contains("Tie it.") && page.contains("Lock it."));
    assert!(!page.contains("<meta name=\"grapharch-tab-base\""));
    assert!(site.page("mooring/chain").await?.contains("Chains"));
    assert!(!site.page_file("mooring/rope").exists());
    let home = site.page("").await?;
    for link in ["mooring/#rope\">Rope", "mooring/chain/\">chains"] {
        assert!(home.contains(link), "{home}");
    }
    Ok(())
}

#[tokio::test]
async fn an_address_that_a_page_has_is_no_former_address() -> Result<()> {
    let site = Harbour::publish(&[
        ("README.md", "---\naliases: [/]\n---\n# Harbour\n"),
        (
            "crane.md",
            "---\naliases: [/hoist/, /Quay/]\n---\n# Crane\n",
        ),
        (
            "quay.md",
            "---\naliases: [/hoist/]\n---\n# Quay\n",
        ),
    ])
    .await?;
    let messages = site.messages();
    for lost in [
        "the address / does not redirect to README.md",
        "the address /Quay/ does not redirect to crane.md",
        "the address /hoist/ does not redirect to quay.md",
    ] {
        assert!(messages.contains(lost), "{messages}");
    }
    assert!(site.page("hoist").await?.contains("Continue to Crane"));
    assert!(site.page("quay").await?.contains("<title>Quay"));
    Ok(())
}

#[tokio::test]
async fn mkdocs_and_mdbook_sites_keep_their_navigation() -> Result<()> {
    let site = Harbour::publish(&[
        (
            "mkdocs.yml",
            "site_name: Harbour\nnav:\n  - index.md\n  - Quays:\n    - \
             quay/index.md\n    - quay.md\n  - Cranes: crane/README.md\n",
        ),
        ("docs/index.md", "# Harbour\n"),
        ("docs/quay.md", "# Quay\n"),
        ("docs/quay/index.md", "# Quay folder\n"),
        ("docs/crane/README.md", "# Crane\n"),
        ("docs/crane/index.md", "# Crane\n"),
    ])
    .await?;
    site.reports("quay/index.md", "quay.md");
    site.reports("crane/README.md", "crane/index.md");
    let home = site.page("").await?;
    assert!(home.contains("quay/\""), "{home}");
    assert!(home.contains("Cranes"), "a copy keeps its entry");
    assert!(!home.contains("Quay folder"));

    let site = Harbour::publish(&[
        ("book.toml", "[book]\ntitle = \"Harbour\"\n"),
        (
            "src/SUMMARY.md",
            "# Summary\n\n- [Quay](quay.md)\n- [Folder](quay/index.md)\n- \
             [Crane](crane.md)\n- [Cranes](crane/index.md)\n",
        ),
        ("src/quay.md", "# Quay\n"),
        ("src/quay/index.md", "# Quay folder\n"),
        ("src/crane.md", "# Crane\n"),
        ("src/crane/index.md", "# Crane folder\n"),
    ])
    .await?;
    // The first chapter is the home page, so the folder has the address.
    site.reports("crane/index.md", "crane.md");
    assert!(site.page("").await?.contains("Quay"));
    assert!(site.page("quay").await?.contains("Quay folder"));
    assert!(!site.page("").await?.contains("Crane folder"));
    Ok(())
}
