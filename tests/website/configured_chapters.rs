//! A configured website has the built-in chapters a zero-configuration
//! build has, Documentation, Code, Data and Repository, unless its profile
//! omits them, and the chapters its definitions declare. Each chapter with
//! quality issues ends its sidebar with a link to its own report.
use {
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{Publication, PublishOutcome, Publisher},
    },
    grapharch_core::{build_policy::BuildPolicy, diagnostics::Severity},
    std::path::Path,
};

const PREFIXES: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n\
                        @prefix dct: <http://purl.org/dc/terms/> .\n\
                        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> \
                        .\n";

const HARBOUR: &str = r#"@prefix hb: <https://example.test/harbour/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix vann: <http://purl.org/vocab/vann/> .
hb: a owl:Ontology ; rdfs:label "Harbour ontology"@en ;
  vann:preferredNamespacePrefix "hb" ;
  vann:preferredNamespaceUri "https://example.test/harbour/" ;
  dct:description "Berths."@en ; dct:modified "2026-05-04" .
hb:Berth a owl:Class ; rdfs:label "berth"@en ;
  dct:description "A place where a vessel moors."@en ; rdfs:isDefinedBy hb: .
"#;

/// Terms defined by an ontology no file declares: an
/// `undeclared-ontology` issue of the file's Data page.
const UNDECLARED: &str = r#"@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<https://example.test/terms/T> a owl:Class ; rdfs:label "term"@en ;
  rdfs:isDefinedBy <https://example.test/missing/> .
"#;

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// A Rust crate with documentation, an ontology and the definitions of a
/// configured website whose profile states `profile`, beside `extra`.
fn fixture(profile: &str, extra: &str) -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    let path = root.path();
    write(
        path,
        "Cargo.toml",
        "[package]\nname = \"harbour\"\nversion = \"0.1.0\"\nedition = \
         \"2021\"\nlicense = \"MIT\"\ndescription = \"Berths and moorings.\"\n",
    );
    write(
        path,
        "src/lib.rs",
        "//! Berths and moorings.\n\n/// A berth.\npub struct Berth;\n",
    );
    write(path, "LICENSE", "MIT License\n");
    write(
        path,
        "index.md",
        "---\ntitle: Home\npermalink: /\n---\n# Home\n\nSee the \
         [guide](guide.md).\n",
    );
    write(
        path,
        "guide.md",
        "---\ntitle: Guide\n---\n# Guide\n\nRead the [missing \
         page](missing.md).\n",
    );
    write(
        path,
        "handbook/README.md",
        "---\ntitle: Handbook\n---\n# Handbook\n\nThe handbook.\n",
    );
    write(
        path,
        "handbook/berthing.md",
        "---\ntitle: Berthing\n---\n# Berthing\n\nHow to berth.\n",
    );
    write(
        path,
        "handbook/mooring.md",
        "---\ntitle: Mooring\n---\n# Mooring\n\nHow to moor.\n",
    );
    write(path, "ontology/harbour.ttl", HARBOUR);
    write(path, "ontology/terms.ttl", UNDECLARED);
    write(
        path,
        "project.ttl",
        &format!(
            "{PREFIXES}<urn:project> a ga:Project; dct:title \"Harbour\"; \
             ga:scope <urn:scope>; ga:target <urn:target> .\n<urn:scope> a \
             ga:Scope .\n<urn:target> a ga:Target; ga:scope <urn:scope>; \
             ga:profile <urn:profile>; ga:renderer ga:WebsiteRenderer; \
             ga:publicationUrl <https://example.org/harbour/>; \
             ga:destination \"site\" .\n<urn:profile> a ga:Profile {profile} \
             .\n{extra}"
        ),
    );
    Ok(root)
}

async fn publish(
    root: &Path,
    policy: BuildPolicy,
    output: &Path,
) -> Result<Box<Publication>> {
    let collected = website::collect(
        root,
        &root.join("project.ttl"),
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    let PublishOutcome::Published(publication) =
        Publisher::new(collected.dataset)
            .with_edition(grapharch_core::pdf_name::Edition::Default)
            .with_policy(policy)
            .render(&collected.plan, output)
            .await?
    else {
        panic!("publication expected")
    };
    Ok(publication)
}

fn read(site: &Path, page: &str) -> String {
    std::fs::read_to_string(site.join(page))
        .unwrap_or_else(|error| panic!("{page}: {error}"))
}

/// The header tab labels of a page, in order.
fn tabs(html: &str) -> Vec<String> {
    let start = html
        .find("aria-label=\"Main sections\"")
        .expect("the header has chapter tabs");
    let end = start + html[start..].find("</nav>").unwrap();
    html[start..end]
        .split("</a>")
        .filter_map(|part| part.rsplit('>').next())
        .filter(|label| !label.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The text of the page's quality-issues sidebar item, if any.
fn quality_item(html: &str) -> Option<&str> {
    let start = html.find("<nav class=\"chapter-quality\"")?;
    let end = start + html[start..].find("</nav>")?;
    Some(&html[start..end])
}

const CHAPTER: &str = r#"
<urn:handbook> a ga:Chapter ; rdfs:label "Handbook" ;
  ga:chapterRoute "handbook/" ; ga:sectionOrder 25 .
<urn:handbook:practice> a ga:Section ; rdfs:label "Practice" ;
  ga:sectionOf <urn:handbook> ; ga:sectionOrder 10 ;
  ga:sectionPath "handbook" .
"#;

#[tokio::test]
async fn a_configured_website_has_every_built_in_chapter() -> Result<()> {
    let root = fixture("", "")?;
    let output = tempfile::tempdir()?;
    let publication =
        publish(root.path(), BuildPolicy::Lenient, output.path()).await?;
    let site = &publication.directory;
    for landing in [
        "code/index.html",
        "data/index.html",
        "repository/index.html",
    ] {
        assert!(site.join(landing).is_file(), "{landing}");
    }
    let sitemap = tokio::fs::read_to_string(site.join("sitemap.xml")).await?;
    for route in [
        "repository/",
        "repository/releases/",
        "repository/packages/",
        "repository/licensing/",
        "repository/contributing/",
    ] {
        let expected = format!("https://example.org/harbour/{route}");
        let html =
            tokio::fs::read_to_string(site.join(route).join("index.html"))
                .await?;
        assert!(
            html.contains(&format!("rel=\"canonical\" href=\"{expected}\""))
        );
        assert!(sitemap.contains(&format!("<loc>{expected}</loc>")));
    }
    assert_eq!(tabs(&read(site, "index.html")), [
        "Documentation",
        "Code",
        "Data",
        "Spec",
        "Repository",
        "Quality"
    ]);
    Ok(())
}

#[tokio::test]
async fn a_profile_omits_built_in_chapters() -> Result<()> {
    let root = fixture(
        "; ga:omitChapter ga:CodeChapter, ga:RepositoryChapter, ga:DataChapter",
        "",
    )?;
    let output = tempfile::tempdir()?;
    let publication =
        publish(root.path(), BuildPolicy::Lenient, output.path()).await?;
    let site = &publication.directory;
    for omitted in ["code", "data", "repository"] {
        assert!(!site.join(omitted).exists(), "{omitted}");
    }
    // Without Data, the harbour ontology has no generated specification.
    assert_eq!(tabs(&read(site, "index.html")), ["Documentation"]);
    // Omitting Code keeps no Code pages, even of the repository facts'
    // deliverables, when Repository is shown.
    let root = fixture("; ga:omitChapter ga:CodeChapter", "")?;
    let output = tempfile::tempdir()?;
    let publication =
        publish(root.path(), BuildPolicy::Lenient, output.path()).await?;
    let site = &publication.directory;
    assert!(!site.join("code").exists());
    assert!(site.join("repository/index.html").is_file());
    let html = read(site, "index.html");
    assert!(
        !tabs(&html).contains(&"Code".to_owned()),
        "{:?}",
        tabs(&html)
    );
    Ok(())
}

#[tokio::test]
async fn a_website_declares_its_own_chapter() -> Result<()> {
    let root = fixture("", CHAPTER)?;
    let output = tempfile::tempdir()?;
    let publication =
        publish(root.path(), BuildPolicy::Lenient, output.path()).await?;
    let site = &publication.directory;
    let landing = read(site, "handbook/index.html");
    assert_eq!(tabs(&landing), [
        "Documentation",
        "Code",
        "Handbook",
        "Data",
        "Spec",
        "Repository",
        "Quality"
    ]);
    assert!(landing.contains("Practice"), "{landing}");
    let page = std::fs::read_dir(site.join("handbook"))?
        .filter_map(|entry| entry.ok())
        .find(|entry| entry.path().join("index.html").is_file())
        .map(|entry| {
            read(
                site,
                &format!(
                    "handbook/{}/index.html",
                    entry.file_name().to_string_lossy()
                ),
            )
        })
        .expect("a handbook page");
    for title in ["Practice", "Berthing", "Mooring"] {
        assert!(page.contains(title), "{title}: {page}");
    }
    assert!(page.contains("aria-current=\"page\">Handbook</a>"));
    Ok(())
}

#[tokio::test]
async fn each_chapter_reports_its_own_quality_issues() -> Result<()> {
    let root = fixture("", CHAPTER)?;
    let output = tempfile::tempdir()?;
    let publication =
        publish(root.path(), BuildPolicy::Lenient, output.path()).await?;
    let site = &publication.directory;
    // The broken link of the guide is Documentation's.
    let guide = read(site, "guide/index.html");
    let item = quality_item(&guide).expect("Documentation has issues");
    assert!(
        item.contains("quality-issues-documentation.html"),
        "{item}"
    );
    assert!(item.contains("Quality issues (1)"), "{item}");
    let report = read(site, "quality-issues-documentation.html");
    assert!(report.contains("missing.md"), "{report}");
    assert!(
        !report.contains("undeclared-ontology"),
        "{report}"
    );
    // The undeclared ontology is Data's.
    let data = read(site, "data/index.html");
    let item = quality_item(&data).expect("Data has issues");
    assert!(
        item.contains("quality-issues-data.html"),
        "{item}"
    );
    let report = read(site, "quality-issues-data.html");
    assert!(report.contains("undeclared-ontology"), "{report}");
    assert!(!report.contains("missing.md"), "{report}");
    // The report is its chapter's: the chapter's tab is current and the
    // item, the sidebar's last, is the current page.
    assert!(
        report.contains("aria-current=\"page\">Data</a>"),
        "{report}"
    );
    let item = quality_item(&report).expect("the report's own item");
    assert!(item.contains("aria-current=\"page\""), "{item}");
    // Code and the custom chapter have none, so no item.
    assert_eq!(quality_item(&read(site, "code/index.html")), None);
    assert_eq!(
        quality_item(&read(site, "handbook/index.html")),
        None
    );
    assert!(!site.join("quality-issues-code.html").exists());
    // No page links the complete report, which the build summary names.
    assert!(site.join("quality-issues.html").is_file());
    for page in ["index.html", "guide/index.html", "data/index.html"] {
        assert!(
            !read(site, page).contains("href=\"quality-issues.html\"") &&
                !read(site, page).contains("/quality-issues.html\""),
            "{page} links the complete report"
        );
    }
    Ok(())
}

/// Two classes that exclude each other, and a resource in both.
const CONTRADICTION: &str = r#"@prefix hb: <https://example.test/harbour/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
hb:Vessel a owl:Class ; owl:disjointWith hb:Berth .
hb:mistake a hb:Vessel , hb:Berth .
"#;

#[tokio::test]
async fn the_quality_chapter_says_what_was_checked_and_found() -> Result<()> {
    let root = fixture("", CHAPTER)?;
    write(root.path(), "data/mistake.ttl", CONTRADICTION);
    let output = tempfile::tempdir()?;
    let publication =
        publish(root.path(), BuildPolicy::Lenient, output.path()).await?;
    let site = &publication.directory;
    // Every page has the tab, with the chapter's own name.
    for page in ["index.html", "data/index.html", "handbook/index.html"] {
        assert!(
            read(site, page).contains("quality-issues-overview.html\""),
            "{page}"
        );
    }
    let overview = read(site, "quality-issues-overview.html");
    assert!(
        overview.contains("aria-current=\"page\">Quality</a>"),
        "{overview}"
    );
    for text in [
        "RDF sources",
        "Derived facts",
        "inference-engine",
        "./quality-issues-data.html\">Data</a>",
        "./quality-issues-documentation.html\">Documentation</a>",
        "./quality-issues.html\"",
        "./quality-issues-of-undeclared-ontology.html\"",
    ] {
        assert!(overview.contains(text), "{text}: {overview}");
    }
    assert!(!overview.contains("not checked"), "{overview}");
    // A chapter's own report leads to it, also in a website without tabs.
    let data = read(site, "quality-issues-data.html");
    assert!(
        data.contains("Quality of the whole website</a>"),
        "{data}"
    );
    // What the engine finds has a page, which leads to its explanation.
    let kind = read(
        site,
        "quality-issues-of-data-quality-memberofdisjointclasses.html",
    );
    assert!(
        kind.contains("https://ekgf.org/ontology/data-quality#"),
        "{kind}"
    );
    assert!(kind.contains("mistake"), "{kind}");
    // A kind of GraphArch's own is explained, and links the page.
    let kind = read(site, "quality-issues-of-undeclared-ontology.html");
    assert!(kind.contains("<a href=\"./data/"), "{kind}");
    assert!(
        kind.contains("aria-current=\"page\">Quality</a>"),
        "{kind}"
    );
    // The complete report is in the chapter too.
    assert!(
        read(site, "quality-issues.html")
            .contains("aria-current=\"page\">Quality</a>")
    );
    Ok(())
}

#[tokio::test]
async fn the_quality_chapter_can_be_omitted() -> Result<()> {
    let root = fixture("; ga:omitChapter ga:QualityChapter", CHAPTER)?;
    let output = tempfile::tempdir()?;
    let publication =
        publish(root.path(), BuildPolicy::Lenient, output.path()).await?;
    let site = &publication.directory;
    assert!(!site.join("quality-issues-overview.html").exists());
    assert!(
        !site
            .join("quality-issues-of-undeclared-ontology.html")
            .exists()
    );
    assert!(!read(site, "index.html").contains("quality-issues-overview"));
    assert!(site.join("quality-issues-data.html").is_file());
    Ok(())
}

#[tokio::test]
async fn invalid_chapter_declarations_are_quality_issues() -> Result<()> {
    // No route or order, two labels, a section without a path and one of
    // an undeclared chapter, and a chapter with no pages.
    let declarations = r#"
<urn:handbook> a ga:Chapter ; rdfs:label "Handbook", "Manual" .
<urn:handbook:practice> a ga:Section ; rdfs:label "Practice" ;
  ga:sectionOf <urn:handbook> ; ga:sectionPath "handbook" .
<urn:handbook:empty> a ga:Section ; rdfs:label "Empty" ;
  ga:sectionOf <urn:handbook> .
<urn:orphan> a ga:Section ; rdfs:label "Orphan" ; ga:sectionOf <urn:nowhere> .
<urn:vacant> a ga:Chapter ; rdfs:label "Vacant" ; ga:chapterRoute "vacant/" ;
  ga:sectionOrder 50 .
"#;
    for (policy, passes) in [
        (BuildPolicy::Lenient, true),
        (
            BuildPolicy::Strict { threshold: Severity::Warning },
            false,
        ),
    ] {
        let root = fixture("", declarations)?;
        let output = tempfile::tempdir()?;
        let publication = publish(root.path(), policy, output.path()).await?;
        let site = &publication.directory;
        // The fallbacks: the first label, a route from it, the default
        // order; the empty chapter has no tab.
        let landing = read(site, "handbook/index.html");
        assert_eq!(tabs(&landing), [
            "Documentation",
            "Code",
            "Data",
            "Spec",
            "Handbook",
            "Repository",
            "Quality"
        ]);
        assert!(!site.join("vacant").exists());
        let report = read(site, "quality-issues.html");
        for code in ["invalid-chapter-declaration", "empty-chapter"] {
            assert!(report.contains(code), "{code}: {report}");
        }
        // The accepted chapter's own problems are its report's; the rest
        // are Repository's.
        let own = read(site, "quality-issues-handbook.html");
        assert!(own.contains("declares 2 labels"), "{own}");
        assert!(!own.contains("urn:vacant"), "{own}");
        let repository = read(site, "quality-issues-repository.html");
        assert!(repository.contains("urn:vacant"), "{repository}");
        assert!(repository.contains("urn:orphan"), "{repository}");
        assert_eq!(
            publication.conclude(Default::default()).is_ok(),
            passes,
            "{policy:?}"
        );
    }
    Ok(())
}
