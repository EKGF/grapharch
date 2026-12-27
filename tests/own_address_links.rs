//! A link that spells out the website's own public address leads to a page of
//! the website, so the build checks it as it does any other link. What is
//! published beside the website, such as another version, is not in the build
//! and is no mistake.
use {
    anyhow::{Result, ensure},
    std::{path::Path, process::Command},
};

const PREFIXES: &str = "@prefix ga: \
                        <https://ekgf.org/ontology/grapharch#> .\n@prefix \
                        dct: <http://purl.org/dc/terms/> .\n";
const CODE: &str = "own-address-not-found";

/// A harbour website at `https://example.org/harbour/`, whose home page has
/// `links` and whose project also states `statements`.
fn harbour(links: &[&str], statements: &str) -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    let list: String = links
        .iter()
        .map(|link| format!("- [to](https://example.org/{link})\n"))
        .collect();
    for (name, text) in [
        ("README.md", format!("# Harbour\n\n{list}")),
        (
            "quay.md",
            "---\naliases: [old-quay/]\n---\n# Quay\n\n## Deep \
             water\n\nHere.\n"
                .to_owned(),
        ),
        (
            ".grapharch/grapharch.ttl",
            format!(
                "{PREFIXES}[] a ga:Project ; dct:title \"Harbour\" ; \
                 ga:publicationUrl <https://example.org/harbour/> \
                 {statements} .\n"
            ),
        ),
    ] {
        write(root.path(), name, &text)?;
    }
    Ok(root)
}

fn write(root: &Path, name: &str, text: &str) -> Result<()> {
    let path = root.join("source").join(name);
    std::fs::create_dir_all(path.parent().expect("a file has a folder"))?;
    std::fs::write(path, text)?;
    Ok(())
}

/// Build the website of `root` strictly and return what the build reports.
fn build(root: &Path) -> Result<String> { build_with(root, &[]) }

fn build_with(root: &Path, arguments: &[&str]) -> Result<String> {
    build_at(root, "--strict", arguments)
}

fn build_at(root: &Path, strict: &str, arguments: &[&str]) -> Result<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["--verbose", "build", "source", "--output", "output"])
        .args(["--offline", strict])
        .args(arguments)
        .current_dir(root)
        .output()?;
    let log = String::from_utf8_lossy(&output.stderr).into_owned();
    ensure!(output.status.success(), "{log}");
    Ok(log)
}

/// The links of the home page, and the quality report.
fn published(root: &Path) -> Result<(String, String)> {
    let site = root.join("output/site");
    let report = site.join("quality-issues.html");
    Ok((
        std::fs::read_to_string(site.join("index.html"))?,
        if report.exists() {
            std::fs::read_to_string(report)?
        } else {
            String::new()
        },
    ))
}

#[test]
fn a_missing_folder_is_one_warning_and_its_links_remain() -> Result<()> {
    let root = harbour(
        &[
            "harbour/gallery/",
            "harbour/gallery/red/index.html",
            "harbour/gallery/red/boat.pdf",
            "harbour/quay/",
        ],
        "",
    )?;
    build(root.path())?;
    let (home, report) = published(root.path())?;
    assert!(
        home.contains("href=\"gallery/red/boat.pdf\""),
        "{home}"
    );
    assert_eq!(
        report
            .matches("https://example.org/harbour/gallery/, which is")
            .count(),
        1,
        "{report}"
    );
    assert!(report.contains("3 different links"), "{report}");
    assert!(
        report.contains("ga:publishedSeparately &quot;gallery/&quot;"),
        "{report}"
    );
    Ok(())
}

#[test]
fn a_missing_file_and_a_missing_heading_are_reported() -> Result<()> {
    let root = harbour(
        &[
            "harbour/quay/chart.pdf",
            "harbour/quay/#deep-water",
            "harbour/quay/#shallow-water",
        ],
        "",
    )?;
    build(root.path())?;
    let (home, report) = published(root.path())?;
    assert!(
        home.contains("href=\"quay/#shallow-water\""),
        "{home}"
    );
    assert!(
        report.contains("harbour/quay/chart.pdf"),
        "{report}"
    );
    assert!(report.contains("#shallow-water"), "{report}");
    assert!(!report.contains("#deep-water"), "{report}");
    Ok(())
}

#[test]
fn pages_versions_previews_and_redirects_are_no_issues() -> Result<()> {
    let root = harbour(
        &[
            "harbour",
            "harbour/",
            "harbour/quay",
            "harbour/quay/index.html",
            "harbour/quay/?print=1#top",
            "harbour/old-quay/",
            "harbour/sitemap.xml",
            "harbour/provenance.html",
            "harbour/v1.2/quay/",
            "harbour/2.0.1/",
            "harbour/latest/quay/",
            "harbour/main/",
            "harbour/pr-12/quay/",
            "harbour/versions/first/",
            "elsewhere/",
        ],
        "",
    )?;
    let log = build(root.path())?;
    let (_, report) = published(root.path())?;
    assert!(!log.contains(CODE), "{log}");
    assert!(!report.contains(CODE), "{report}");
    Ok(())
}

#[test]
fn a_folder_that_is_published_separately_is_no_issue() -> Result<()> {
    let root = harbour(
        &["harbour/gallery/red/", "harbour/stories/one/"],
        "; ga:publishedSeparately \"gallery/\", \"stories\"",
    )?;
    let log = build(root.path())?;
    let (home, _) = published(root.path())?;
    assert!(home.contains("href=\"gallery/red/\""), "{home}");
    assert!(!log.contains(CODE), "{log}");
    Ok(())
}

#[test]
fn only_the_project_says_what_is_published_separately() -> Result<()> {
    let root = harbour(&["harbour/gallery/red/"], "")?;
    write(
        root.path(),
        "vocabularies/copied.ttl",
        &format!(
            "{PREFIXES}[] a ga:SiteOverlay ; ga:publishedSeparately \
             \"gallery/\" .\n"
        ),
    )?;
    let log = build(root.path())?;
    assert!(log.contains(CODE), "{log}");
    assert!(log.contains("unusable-grapharch-hint"), "{log}");
    Ok(())
}

#[test]
fn a_folder_of_the_project_must_be_beneath_the_website() -> Result<()> {
    for folder in ["", "/", "../gallery/", "/gallery/", "https://a.example/"] {
        let root = harbour(
            &["harbour/quay/"],
            &format!("; ga:publishedSeparately \"{folder}\""),
        )?;
        let error = build(root.path()).expect_err(folder).to_string();
        assert!(error.contains("publishedSeparately"), "{error}");
    }
    Ok(())
}

#[test]
fn the_longest_address_decides_whose_page_it_is() -> Result<()> {
    let root = harbour(
        &["harbour/boats/red/", "harbour/quay/"],
        "; ga:siteRegistry ( [ a ga:RegisteredSite ; ga:repository \
         <https://github.com/example-org/boats> ; ga:url \
         \"https://example.org/harbour/boats/\" ] )",
    )?;
    let log = build(root.path())?;
    let (home, _) = published(root.path())?;
    assert!(
        home.contains("href=\"https://example.org/harbour/boats/red/\""),
        "{home}"
    );
    assert!(home.contains("href=\"quay/\""), "{home}");
    assert!(!log.contains(CODE), "{log}");
    Ok(())
}

/// The specifications of a website are written after its pages, so they are
/// known by their planned addresses.
#[test]
fn a_specification_of_the_website_is_no_issue() -> Result<()> {
    let root = tempfile::tempdir()?;
    let links: String = [
        "spec/finance/",
        "spec/finance/index.html",
        "pdf/finance.pdf",
        "spec/unknown/",
        "pdf/unknown.pdf",
    ]
    .iter()
    .map(|link| format!("- [to](https://example.org/quay/{link})\n"))
    .collect();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/chapters/specs-single");
    for name in ["model/finance.ttl", "site-config/publication.ttl"] {
        let text = std::fs::read_to_string(fixture.join(name))?;
        write(root.path(), name, &text)?;
    }
    write(
        root.path(),
        "README.md",
        &format!("# Finance\n\n{links}"),
    )?;
    build_with(root.path(), &[
        "--site-url",
        "https://example.org/quay/",
    ])?;
    let site = root.path().join("output/site");
    assert!(site.join("spec/finance/index.html").is_file());
    assert!(site.join("pdf/finance.pdf").is_file());
    let (_, report) = published(root.path())?;
    assert!(!report.contains("quay/spec/finance"), "{report}");
    assert!(!report.contains("quay/pdf/finance"), "{report}");
    assert!(!report.contains("quay/spec/, which"), "{report}");
    assert!(report.contains("quay/spec/unknown/"), "{report}");
    assert!(
        report.contains("quay/pdf/unknown.pdf"),
        "{report}"
    );
    Ok(())
}

/// A specification is written after the pages that link to it, so those links
/// are checked at the end, and fail no more builds than the others.
#[test]
fn a_page_that_a_specification_lacks_is_a_warning() -> Result<()> {
    let root = tempfile::tempdir()?;
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/chapters/specs-single");
    for name in ["model/finance.ttl", "site-config/publication.ttl"] {
        let mut text = std::fs::read_to_string(fixture.join(name))?;
        if name.ends_with("publication.ttl") {
            text.push_str(
                "\n<urn:test:specification> ga:routeAlias \"/former/\" .\n",
            );
        }
        write(root.path(), name, &text)?;
    }
    let links: String = [
        "spec/finance/",
        "spec/finance/style.css",
        "spec/finance/boats/red/",
        "spec/finance/boats/blue/",
        "spec/finance/#no-such-heading",
        "former/#moved",
        "former/boats.html",
    ]
    .iter()
    .map(|link| format!("- [to](https://example.org/quay/{link})\n"))
    .collect();
    write(
        root.path(),
        "README.md",
        &format!("# Finance\n\n{links}"),
    )?;
    let site = ["--site-url", "https://example.org/quay/"];
    let log = build_with(root.path(), &site)?;
    let issues: Vec<_> =
        log.lines().filter(|line| line.contains(CODE)).collect();
    for (line, address, links) in [
        (
            5,
            "quay/spec/finance/boats/",
            "2 different links lead",
        ),
        (
            7,
            "quay/spec/finance/#no-such-heading",
            "1 link leads",
        ),
        (9, "quay/former/boats.html", "1 link leads"),
    ] {
        assert!(
            issues.iter().any(|issue| {
                issue.contains(&format!("README.md:{line}: ")) &&
                    issue.contains(address) &&
                    issue.contains(links)
            }),
            "{address}: {log}"
        );
    }
    assert_eq!(issues.len(), 3, "{log}");
    let failure = build_at(root.path(), "--strict=warning", &site)
        .expect_err("warnings fail this build");
    assert!(failure.to_string().contains(CODE), "{failure}");
    Ok(())
}

/// What the harbour project states to publish a website that hosts the
/// specification of `quay.ttl`. The last statement stays open.
const HOSTED: &str = r##"; ga:target <urn:x:site>, <urn:x:spec> .
<urn:x:scope> a ga:Scope .
<urn:x:profile> a ga:Profile .
<urn:x:site> a ga:Target ; dct:title "Harbour" ;
    ga:scope <urn:x:scope> ; ga:profile <urn:x:profile> ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "site" .
<urn:x:spec-scope> a ga:Scope .
<urn:x:spec-profile> a ga:Profile .
<urn:x:spec> a ga:Target ; dct:title "Quay" ;
    ga:ontologySource "quay.ttl" ;
    ga:scope <urn:x:spec-scope> ; ga:profile <urn:x:spec-profile> ;
    ga:renderer ga:SpecificationRenderer ;
    ga:documentType ga:SpecificationDocument ;
    ga:slug "quay" ; ga:destination "spec/quay" ;
    ga:publisher <urn:x:authority> ; ga:publicationStatus "Draft" ;
    ga:publicationDate "2026-01-01"^^<http://www.w3.org/2001/XMLSchema#date> ;
    ga:thisVersion <https://example.org/harbour/spec/quay/> ;
    ga:latestVersion <https://example.org/harbour/spec/quay/> .
<urn:x:authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ;
    <http://www.w3.org/2000/01/rdf-schema#label> "Harbour office" ;
    ga:slug "harbour" ; ga:shortName "HO" ; ga:accentColor "#123456""##;

const QUAY: &str = r##"@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
@prefix vann: <http://purl.org/vocab/vann/> .
<https://example.org/quay#> a owl:Ontology ; rdfs:label "Quay"@en ;
    dct:description "The quay." ; rdfs:comment "Quays." ;
    skos:scopeNote "Draft." ;
    vann:preferredNamespaceUri "https://example.org/quay#" ;
    vann:preferredNamespacePrefix "quay" .
<https://example.org/quay#Berth> a owl:Class ; rdfs:label "Berth"@en ;
    dct:description "A place for a ship."@en ;
    rdfs:isDefinedBy <https://example.org/quay#> .
"##;

/// A declared website publishes the specifications of its ontologies itself,
/// also when they state their own addresses.
#[test]
fn a_page_that_a_hosted_specification_lacks_is_a_warning() -> Result<()> {
    let root = harbour(
        &["harbour/spec/quay/", "harbour/spec/quay/boats/"],
        HOSTED,
    )?;
    // A project with targets needs a name.
    let definitions = root.path().join("source/.grapharch/grapharch.ttl");
    let text = std::fs::read_to_string(&definitions)?
        .replace("[] a ga:Project", "<urn:x:harbour> a ga:Project");
    std::fs::write(&definitions, text)?;
    write(root.path(), "quay.ttl", QUAY)?;
    let log = build(root.path())?;
    let issues: Vec<_> =
        log.lines().filter(|line| line.contains(CODE)).collect();
    assert_eq!(issues.len(), 1, "{log}");
    assert!(
        issues[0].contains("harbour/spec/quay/boats/"),
        "{log}"
    );
    Ok(())
}

/// The header, the footer and the navigation are on every page, so what they
/// link to is reported once, also when it is stated without the address.
#[test]
fn a_dead_link_of_the_header_footer_or_navigation_is_one_issue() -> Result<()> {
    let root = harbour(
        &["harbour/gallery/"],
        "; ga:publishedSeparately \"stories/\" .\n<urn:x:overlay> a \
         ga:SiteOverlay ; ga:headerLink <urn:x:gallery>, <urn:x:quay> ; \
         ga:footerGroup <urn:x:more> .\n\
         <urn:x:gallery> dct:title \"Gallery\" ; ga:order 1 ; ga:url \
         \"https://example.org/harbour/gallery/\" .\n<urn:x:quay> dct:title \
         \"Quay\" ; ga:order 2 ; ga:url \"quay/#deep-water\" .\n<urn:x:more> \
         dct:title \"More\" ; ga:order 1 ; ga:footerLink \
         <urn:x:tides>, <urn:x:stories> .\n<urn:x:tides> dct:title \
         \"Tides\" ; ga:order 1 ; ga:url \"tides/\" .\n<urn:x:stories> \
         dct:title \"Stories\" ; ga:order 2 ; ga:url \"stories/one/\"",
    )?;
    let log = build(root.path())?;
    let issues: Vec<_> =
        log.lines().filter(|line| line.contains(CODE)).collect();
    assert_eq!(issues.len(), 2, "{log}");
    assert!(
        issues.iter().any(|issue| {
            issue.contains("README.md:3: ") &&
                issue.contains("1 link and a header link lead there")
        }),
        "{log}"
    );
    assert!(
        issues.iter().any(|issue| {
            issue.contains("harbour/tides/") &&
                issue.contains("a footer link leads there")
        }),
        "{log}"
    );
    Ok(())
}
