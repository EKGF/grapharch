//! A page about something that an RDF file describes too: each keeps its own
//! title and description, and the build says nothing about the difference.
use {
    anyhow::{Result, ensure},
    scraper::{Html, Selector},
    tokio::process::Command,
};

const GUIDE: &str = "---\ntitle: Harbour guide\nSTATED\ngrapharch:\n  subject: \
                     https://example.test/harbour/\n---\nHow to moor.\n";
const HARBOUR: &str = r#"@prefix hb: <https://example.test/harbour/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
hb: a owl:Ontology ;
  dct:title "Harbour ontology"@en, "Havenontologie"@nl ;
  dct:description "The terms of a harbour."@en, "De termen van een haven."@nl ;
  ga:navigationOrder 3 ; ga:order 7 .
hb:Berth a owl:Class ; rdfs:label "berth"@en ;
  rdfs:comment "A place for a ship."@en ; rdfs:isDefinedBy hb: .
"#;

struct Site {
    root: tempfile::TempDir,
    log:  String,
}

impl Site {
    async fn build(files: &[(&str, &str)]) -> Result<Self> {
        let root = tempfile::tempdir()?;
        for (path, text) in files {
            let path = root.path().join("source").join(path);
            tokio::fs::create_dir_all(path.parent().unwrap()).await?;
            tokio::fs::write(path, text).await?;
        }
        let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "source", "--output", "output"])
            .current_dir(root.path())
            .output()
            .await?;
        let log = String::from_utf8_lossy(&output.stderr).into_owned();
        ensure!(output.status.success(), "{log}");
        Ok(Self { root, log })
    }

    async fn page(&self, address: &str) -> Result<String> {
        let path = self.root.path().join("output/site").join(address);
        Ok(tokio::fs::read_to_string(path.join("index.html")).await?)
    }

    /// The titles of the guide and of the page before it in the sidebar.
    async fn navigation(&self) -> Result<Vec<String>> {
        let html = Html::parse_document(&self.page("").await?);
        let links = Selector::parse("nav a").unwrap();
        let mut titles = Vec::new(); // bounded: one small page.
        for link in html.select(&links) {
            let title = link.text().collect::<String>().trim().to_owned();
            if ["Harbour guide", "Anchors"].contains(&title.as_str()) &&
                !titles.contains(&title)
            {
                titles.push(title);
            }
        }
        Ok(titles)
    }
}

fn description(html: &str) -> Option<String> {
    let html = Html::parse_document(html);
    let meta = Selector::parse("meta[name=description]").unwrap();
    Some(html.select(&meta).next()?.attr("content")?.to_owned())
}

#[tokio::test]
async fn a_page_and_an_ontology_keep_their_own_titles() -> Result<()> {
    let guide = GUIDE.replace("STATED", "description: How a ship moors.");
    let site = Site::build(&[
        ("index.md", "# Harbour\n"),
        ("anchors.md", "# Anchors\n"),
        ("guide.md", &guide),
        ("harbour.ttl", HARBOUR),
    ])
    .await?;
    let html = site.page("guide").await?;
    ensure!(html.contains("<title>Harbour guide"), "{html}");
    assert_eq!(
        description(&html).as_deref(),
        Some("How a ship moors.")
    );
    // The name of the only ontology is that of the website.
    let home = site.page("").await?;
    ensure!(home.contains("Harbour ontology"), "{home}");
    // The RDF file places the page, which would come after the others.
    assert_eq!(site.navigation().await?, [
        "Harbour guide",
        "Anchors"
    ]);
    for part in ["competing", "Harbour guide", "Havenontologie"] {
        ensure!(!site.log.contains(part), "{part}: {}", site.log);
    }
    Ok(())
}

#[tokio::test]
async fn what_a_page_does_not_state_comes_from_the_ontology() -> Result<()> {
    let site = Site::build(&[
        ("index.md", "# Harbour\n"),
        (
            "anchors.md",
            "---\ntitle: Anchors\nnav_order: 4\n---\nText.\n",
        ),
        (
            "guide.md",
            &GUIDE.replace("STATED", "nav_order: 5"),
        ),
        ("harbour.ttl", HARBOUR),
    ])
    .await?;
    assert_eq!(
        description(&site.page("guide").await?).as_deref(),
        Some("The terms of a harbour.")
    );
    // The page places itself.
    assert_eq!(site.navigation().await?, [
        "Anchors",
        "Harbour guide"
    ]);
    Ok(())
}

#[tokio::test]
async fn an_ontology_with_two_titles_has_the_first_everywhere() -> Result<()> {
    let files = [
        ("index.md", "# Harbour\n"),
        (
            "guide.md",
            "---\ngrapharch:\n  subject: \
             https://example.test/harbour/\n---\n# Guide\n\nText.\n",
        ),
        ("harbour.ttl", HARBOUR),
        (
            "zones/port.ttl",
            "<https://example.test/harbour/>\n  \
             <http://purl.org/dc/terms/title>\n    \"A port\"@en .\n",
        ),
    ];
    let site = Site::build(&files).await?;
    ensure!(
        site.page("").await?.contains("A port"),
        "the website has the first title"
    );
    // The heading of the page is its own title.
    let guide = site.page("guide").await?;
    ensure!(guide.contains("<title>Guide"), "{guide}");
    for part in [
        "text-stated-twice",
        "\"A port\" in zones/port.ttl (line 3)",
        "\"Harbour ontology\" in harbour.ttl (line 7)",
    ] {
        ensure!(
            site.log.contains(part),
            "{part} is not in: {}",
            site.log
        );
    }
    assert_eq!(
        site.log.matches("in zones/port.ttl (line 3)").count(),
        1,
        "{}",
        site.log
    );
    ensure!(
        !site.log.contains("competing-source-annotations"),
        "{}",
        site.log
    );
    Ok(())
}

#[tokio::test]
async fn an_ontology_can_have_several_paragraphs() -> Result<()> {
    let paragraphs = "ga:order 7 ;\n  rdfs:comment \"Ships moor here.\"@en, \
                      \"Pilots help.\"@en ;\n  dct:description \"It has \
                      quays.\"@en .";
    let harbour = HARBOUR.replace("ga:order 7 .", paragraphs);
    let site = Site::build(&[("harbour.ttl", &harbour)]).await?;
    ensure!(
        !site.log.contains("text-stated-twice"),
        "{}",
        site.log
    );
    Ok(())
}

#[tokio::test]
async fn a_page_with_two_titles_has_the_first() -> Result<()> {
    let site = Site::build(&[
        ("index.md", "# Harbour\n"),
        (
            "quay.md",
            "---\ntitle: Quays\ntitle: Berths\n---\nText.\n",
        ),
    ])
    .await?;
    let html = site.page("quay").await?;
    ensure!(html.contains("<title>Quays"), "{html}");
    for part in ["frontmatter-key-repeated", "quay.md:3", "line 2"] {
        ensure!(
            site.log.contains(part),
            "{part} is not in: {}",
            site.log
        );
    }
    Ok(())
}
