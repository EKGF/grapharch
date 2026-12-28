//! Hints refine a website that MkDocs, mdBook or Docusaurus configures, as
//! they refine GraphArch's own. The configuration of the tool counts where no
//! hint says otherwise.
use {
    anyhow::{Result, ensure},
    std::process::Command,
};

const PREFIXES: &str = "@prefix ga: \
                        <https://ekgf.org/ontology/grapharch#> .\n@prefix \
                        dct: <http://purl.org/dc/terms/> .\n";
const DEFINITIONS: &str = ".grapharch/grapharch.ttl";

/// A harbour's website, as one of the tools configures it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    MkDocs,
    MdBook,
    Docusaurus,
}

struct Harbour {
    root: tempfile::TempDir,
    tool: Tool,
}

/// What one build published.
struct Built {
    log:   String,
    home:  String,
    style: String,
    graph: String,
}

impl Tool {
    const ALL: [Self; 3] = [Self::MkDocs, Self::MdBook, Self::Docusaurus];

    /// The directory of the pages.
    fn content(self) -> &'static str {
        if self == Self::MdBook { "src" } else { "docs" }
    }

    /// Where the website has the page `name` of the content directory.
    fn page(self, name: &str) -> String {
        if self == Self::Docusaurus {
            format!("docs/{name}/index.html")
        } else {
            format!("{name}/index.html")
        }
    }
}

impl Harbour {
    fn of(tool: Tool, files: &[(&str, &str)]) -> Self {
        let harbour = Self { root: tempfile::tempdir().unwrap(), tool };
        let content = tool.content();
        for (page, text) in [
            ("index.md", "# Welcome\n\nShips call here.\n"),
            ("berths.md", "# Berths\n\nThree berths.\n"),
            ("drafts/plan.md", "# Plan\n\nNot yet.\n"),
        ] {
            harbour.write(&format!("{content}/{page}"), text);
        }
        match tool {
            Tool::MkDocs => {
                harbour.write(
                    "mkdocs.yml",
                    "site_name: Harbour\nsite_url: \
                     https://harbour.example.org/\nrepo_url: \
                     https://git.example.org/harbour\ntheme:\n  name: \
                     material\n  palette:\n    primary: teal\nnav:\n  - \
                     Welcome: index.md\n  - Berths: berths.md\n  - Later:\n      \
                     - Plan: drafts/plan.md\n",
                );
            },
            Tool::MdBook => {
                harbour.write("book.toml", "[book]\ntitle = \"Harbour\"\n");
                harbour.write(
                    "src/SUMMARY.md",
                    "# Summary\n\n- [Welcome](index.md)\n- \
                     [Berths](berths.md)\n\n# Later\n\n- \
                     [Plan](drafts/plan.md)\n",
                );
            },
            Tool::Docusaurus => {
                harbour.write(
                    "docusaurus.config.js",
                    "throw new Error('never run');",
                );
            },
        }
        for (name, text) in files {
            harbour.write(name, text);
        }
        harbour
    }

    /// The website with `statements` about it in the project's definitions.
    fn stating(tool: Tool, statements: &str) -> Self {
        Self::of(tool, &[(
            DEFINITIONS,
            &format!("{PREFIXES}{statements}"),
        )])
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.root.path().join("source").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn build(&self) -> Result<Built> {
        let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["--verbose", "build", "source", "--offline"])
            .args(["--output", "output"])
            .current_dir(self.root.path())
            .output()?;
        let log = String::from_utf8_lossy(&output.stderr).into_owned();
        ensure!(output.status.success(), "{:?}: {log}", self.tool);
        let read = |name: &str| {
            std::fs::read_to_string(self.root.path().join("output").join(name))
        };
        Ok(Built {
            log,
            home: read("site/index.html")?,
            style: read("site/style.css")?,
            graph: read("documentation.nq")?,
        })
    }

    fn publishes(&self, page: &str) -> bool {
        self.root
            .path()
            .join("output/site")
            .join(self.tool.page(page))
            .exists()
    }
}

#[test]
fn a_hint_counts_before_the_configuration_of_the_tool() -> Result<()> {
    for tool in Tool::ALL {
        let harbour = Harbour::stating(
            tool,
            "[] a ga:Project ; dct:title \"Port of Call\" ; ga:publicationUrl \
             <https://port.example.org/> ; ga:repository \
             <https://git.example.org/port> ; ga:tagline \"Mind the tide\" .\n",
        );
        let built = harbour.build()?;
        assert!(
            built.home.contains("Port of Call"),
            "{tool:?}: {}",
            built.home
        );
        assert!(
            built.home.contains("href=\"https://port.example.org/\""),
            "{tool:?}: {}",
            built.home
        );
        assert!(
            !built.home.contains("https://harbour.example.org/") &&
                !built.home.contains("https://git.example.org/harbour"),
            "{tool:?}: {}",
            built.home
        );
        // To replace what the tool says is what the hint is for.
        assert!(
            !built.log.contains("unusable-grapharch-hint"),
            "{tool:?}: {}",
            built.log
        );
    }
    Ok(())
}

#[test]
fn hints_count_in_any_rdf_file_of_an_imported_site() -> Result<()> {
    for tool in Tool::ALL {
        let harbour = Harbour::of(tool, &[(
            "about/website.ttl",
            &format!(
                "{PREFIXES}[] a ga:Project ; dct:title \"Port of Call\" .\n"
            ),
        )]);
        let built = harbour.build()?;
        assert!(
            built.home.contains("Port of Call"),
            "{tool:?}: {}",
            built.home
        );
        assert!(
            built.log.contains("about/website.ttl"),
            "{tool:?}: {}",
            built.log
        );
    }
    Ok(())
}

#[test]
fn the_home_page_of_an_imported_site_can_hold_hints() -> Result<()> {
    for tool in Tool::ALL {
        let content = tool.content();
        // Exclusions are relative to the source directory everywhere.
        let harbour = Harbour::of(tool, &[(
            &format!("{content}/index.md"),
            &format!(
                "---\ngrapharch:\n  site:\n    title: Port of Call\n    \
                 exclude: [{content}/drafts]\n---\n# Welcome\n"
            ),
        )]);
        let built = harbour.build()?;
        assert!(
            built.home.contains("Port of Call"),
            "{tool:?}: {}",
            built.home
        );
        assert!(!harbour.publishes("drafts/plan"), "{tool:?}");
    }
    Ok(())
}

#[test]
fn an_excluded_page_leaves_the_navigation_with_its_empty_group() -> Result<()> {
    for tool in Tool::ALL {
        let harbour = Harbour::stating(
            tool,
            &format!(
                "[] a ga:Project ; ga:excludeSourcePath \"{}/drafts\" .\n",
                tool.content()
            ),
        );
        let built = harbour.build()?;
        assert!(harbour.publishes("berths"), "{tool:?}");
        assert!(!harbour.publishes("drafts/plan"), "{tool:?}");
        assert!(
            !built.home.contains("drafts/plan") &&
                !built.home.contains(">Later<"),
            "{tool:?}: {}",
            built.home
        );
        assert!(
            !built.graph.contains("Not yet."),
            "{tool:?}: the page is collected"
        );
    }
    Ok(())
}

/// Only its name makes a license a page, so discovery and the check of the
/// exclusions must agree on it. A Docusaurus site has no page for it.
#[test]
fn an_excluded_license_has_no_page() -> Result<()> {
    for tool in Tool::ALL {
        let license = format!("{}/LICENSE", tool.content());
        let text = "Moor here freely.\n";
        let has_page = tool != Tool::Docusaurus;
        let built = Harbour::of(tool, &[(&license, text)]).build()?;
        assert_eq!(
            built.graph.contains(text.trim()),
            has_page,
            "{tool:?}"
        );
        let hint = format!(
            "{PREFIXES}[] a ga:Project ; ga:excludeSourcePath \"{license}\" \
             .\n"
        );
        let built =
            Harbour::of(tool, &[(&license, text), (DEFINITIONS, &hint)])
                .build()?;
        assert!(!built.graph.contains(text.trim()), "{tool:?}");
        assert_eq!(
            built.log.contains("ga:excludeSourcePath"),
            !has_page,
            "{tool:?}: {}",
            built.log
        );
    }
    Ok(())
}

#[test]
fn an_exclusion_that_matches_nothing_is_reported() -> Result<()> {
    for tool in Tool::ALL {
        let harbour = Harbour::stating(
            tool,
            "[] a ga:Project ; ga:excludeSourcePath \"drafts\" .\n",
        );
        let built = harbour.build()?;
        assert!(harbour.publishes("drafts/plan"), "{tool:?}");
        assert!(
            built.log.contains("ga:excludeSourcePath") &&
                built.log.contains("drafts"),
            "{tool:?}: {}",
            built.log
        );
    }
    Ok(())
}

#[test]
fn a_setting_of_the_reference_that_is_not_used_is_reported() -> Result<()> {
    for tool in Tool::ALL {
        // Only a Docusaurus site has no pages of RDF files.
        let permalink = if tool == Tool::Docusaurus {
            "ga:filePermalink [ ga:sourcePath \"docs/a.ttl\" ; ga:permalink \
             \"/a/\" ] ;"
        } else {
            ""
        };
        let harbour = Harbour::of(tool, &[
            (
                DEFINITIONS,
                &format!(
                    "{PREFIXES}[] a ga:Project ; ga:maxReferenceSubjects 5 ; \
                     ga:pdfTermBound 9 ; ga:pdfGranularity ga:PerOntology ; \
                     {permalink} ga:definitions \"about/website.ttl\" , \
                     \"about/tides.ttl\" .\n"
                ),
            ),
            (
                "about/website.ttl",
                &format!(
                    "{PREFIXES}[] a ga:SiteOverlay ; dct:title \"Port of \
                     Call\" .\n"
                ),
            ),
        ]);
        let built = harbour.build()?;
        assert!(
            built.home.contains("Port of Call"),
            "{}",
            built.home
        );
        let reported = |text: &str| {
            built
                .log
                .lines()
                .filter(|line| {
                    line.starts_with("warning: unusable-grapharch-hint") &&
                        line.contains(text)
                })
                .count()
        };
        for setting in [
            "ga:maxReferenceSubjects",
            "ga:pdfTermBound",
            "ga:pdfGranularity",
            "about/tides.ttl",
        ] {
            assert_eq!(reported(setting), 1, "{setting}: {}", built.log);
        }
        assert_eq!(reported("ga:definitions"), 1, "{}", built.log);
        assert_eq!(
            reported("ga:filePermalink"),
            usize::from(tool == Tool::Docusaurus),
            "{}",
            built.log
        );
    }
    Ok(())
}

/// The RDF files among the pages of these tools have pages, whose routes a
/// hint pins.
#[test]
fn a_permalink_pins_the_page_of_an_rdf_file() -> Result<()> {
    for tool in [Tool::MkDocs, Tool::MdBook] {
        let file = format!("{}/tides.ttl", tool.content());
        let harbour = Harbour::of(tool, &[
            (
                &file,
                "<https://harbour.example.org/tides#> a \
                 <http://www.w3.org/2002/07/owl#Ontology> ; \
                 <http://purl.org/dc/terms/title> \"Tides\"@en .\n",
            ),
            (
                DEFINITIONS,
                &format!(
                    "{PREFIXES}[] a ga:Project ; ga:filePermalink [ \
                     ga:sourcePath \"{file}\" ; ga:permalink \
                     \"/high-water/\" ] .\n"
                ),
            ),
        ]);
        let built = harbour.build()?;
        assert!(harbour.publishes("high-water"), "{tool:?}");
        assert!(
            !built.log.contains("ga:filePermalink"),
            "{tool:?}: {}",
            built.log
        );
    }
    Ok(())
}

/// The theme of a hint restyles the imported one property by property. One
/// that names its base starts from that.
#[test]
fn a_theme_refines_the_imported_theme() -> Result<()> {
    let theme = |base: &str| {
        format!(
            "[] a ga:Project ; ga:theme <urn:example:harbour> \
             .\n<urn:example:harbour> a ga:Theme ; {base} ga:contentWidth \
             \"61rem\" .\n"
        )
    };
    let plain = Harbour::of(Tool::MkDocs, &[]).build()?;
    let color = plain
        .graph
        .lines()
        .find(|line| line.contains("grapharch#linkColor> \"#"))
        .and_then(|line| line.split('"').nth(1))
        .expect("the palette gives a link colour")
        .to_owned();
    let refined = Harbour::stating(Tool::MkDocs, &theme("")).build()?;
    assert!(
        refined.style.contains("61rem"),
        "{}",
        refined.style
    );
    assert!(
        refined.style.contains(&color),
        "{color} {}",
        refined.style
    );
    let own = Harbour::stating(
        Tool::MkDocs,
        &theme("ga:baseTheme ga:ReaderTheme ;"),
    )
    .build()?;
    assert!(own.style.contains("61rem"), "{}", own.style);
    assert!(!own.style.contains(&color), "{}", own.style);
    Ok(())
}

#[test]
fn a_navigation_replaces_that_of_the_tool() -> Result<()> {
    for tool in [Tool::MkDocs, Tool::MdBook] {
        let harbour = Harbour::stating(
            tool,
            "[] a ga:Project ; ga:navigation <urn:example:menu> \
             .\n<urn:example:menu> a ga:Navigation ; dct:title \"Menu\" ; \
             ga:navigationRegion \"sidebar\" ; ga:navigationEntry \
             <urn:example:menu:berths> .\n<urn:example:menu:berths> a \
             ga:NavigationEntry ; dct:title \"Where to moor\" ; ga:order 1 ; \
             ga:sourcePath \"berths.md\" .\n",
        );
        let built = harbour.build()?;
        assert!(
            built.home.contains("Where to moor"),
            "{tool:?}: {}",
            built.home
        );
        assert!(
            !built.home.contains(">Later<"),
            "{tool:?}: {}",
            built.home
        );
    }
    Ok(())
}

#[test]
fn a_project_with_targets_still_replaces_the_import() -> Result<()> {
    let harbour = Harbour::stating(
        Tool::MkDocs,
        "<urn:example:harbour> a ga:Project ; dct:title \"Port of Call\" ; \
         ga:contentSource \"docs\" ; ga:target <urn:example:site> \
         .\n<urn:example:site> a ga:Target ; ga:renderer ga:WebsiteRenderer ; \
         ga:destination \"site\" ; ga:scope <urn:example:scope> ; ga:profile \
         <urn:example:profile> .\n<urn:example:scope> a ga:Scope \
         .\n<urn:example:profile> a ga:Profile ; ga:layout \"documentation\" \
         .\n",
    );
    let built = harbour.build()?;
    assert!(
        built.home.contains("Port of Call"),
        "{}",
        built.home
    );
    assert!(
        !built.graph.contains("mkdocs-configuration"),
        "imported"
    );
    Ok(())
}
