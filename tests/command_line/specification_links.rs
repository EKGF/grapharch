//! Where the terms that the generated specification of an ontology names
//! lead: to the page of the website about them, or else to the official
//! specification of a known vocabulary, and never to an address that may lead
//! nowhere.
use {
    anyhow::Result,
    scraper::{Html, Selector},
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const HEAD: &str = "@prefix dct: <http://purl.org/dc/terms/> .\n\
    @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
    @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
    @prefix vann: <http://purl.org/vocab/vann/> .\n\
    @prefix far: <https://elsewhere.example/far/> .\n\
    @prefix note: <https://harbour.example/notes/> .\n\
    @prefix quay: <https://harbour.example/quays/> .\n\
    @prefix ship: <https://harbour.example/ships/> .\n";
const QUAYS: &str = "<https://harbour.example/quays/> a owl:Ontology ;\n\
    rdfs:label \"Quays\" ; dct:modified \"2026-12-01\" ;\n\
    vann:preferredNamespaceUri \"https://harbour.example/quays/\" ;\n\
    vann:preferredNamespacePrefix \"quay\" .\n\
    quay:Quay a owl:Class ; rdfs:label \"quay\" ;\n\
      skos:definition \"Where ships moor.\" ;\n\
      note:remark \"Mind the tide.\" ; far:mark \"Red.\" ;\n\
      rdfs:subClassOf far:Place ,\n\
        [ a owl:Restriction ; owl:onProperty quay:receives ;\n\
          owl:someValuesFrom ship:Ship ] .\n\
    quay:receives a owl:ObjectProperty ; rdfs:label \"receives\" ;\n\
      skos:definition \"Which ship moors.\" ;\n\
      rdfs:domain quay:Quay ; rdfs:range ship:Ship .\n";
const SHIPS: &str = "<https://harbour.example/ships/> a owl:Ontology ;\n\
    rdfs:label \"Ships\" ; dct:modified \"2026-12-01\" ;\n\
    vann:preferredNamespaceUri \"https://harbour.example/ships/\" ;\n\
    vann:preferredNamespacePrefix \"ship\" .\n\
    ship:Ship a owl:Class ; rdfs:label \"ship\" ;\n\
      skos:definition \"What moors.\" .\n";
/// Without a class or another kind of property, it has no specification.
const NOTES: &str = "<https://harbour.example/notes/> a owl:Ontology ;\n\
    rdfs:label \"Notes\" ; dct:modified \"2026-12-01\" ;\n\
    vann:preferredNamespaceUri \"https://harbour.example/notes/\" ;\n\
    vann:preferredNamespacePrefix \"note\" .\n\
    note:remark a owl:AnnotationProperty ; rdfs:label \"remark\" ;\n\
      skos:definition \"What to mind.\" .\n";

struct Site {
    root: tempfile::TempDir,
}

impl Site {
    async fn build(address: &[&str]) -> Result<Self> {
        let root = tempfile::tempdir()?;
        for (file, text) in
            [("quays", QUAYS), ("ships", SHIPS), ("notes", NOTES)]
        {
            tokio::fs::write(
                root.path().join(format!("{file}.ttl")),
                format!("{HEAD}{text}"),
            )
            .await?;
        }
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .args(address)
            .current_dir(root.path())
            .output()
            .await?;
        let report = String::from_utf8(result.stderr)?;
        assert!(result.status.success(), "{report}");
        Ok(Self { root })
    }

    fn specification(&self) -> PathBuf {
        self.root.path().join(".grapharch/output/site/spec/quay")
    }

    async fn page(&self) -> Result<Html> {
        Ok(Html::parse_document(
            &tokio::fs::read_to_string(self.specification().join("index.html"))
                .await?,
        ))
    }
}

fn hrefs(page: &Html, selector: &str) -> Vec<String> {
    page.select(&Selector::parse(selector).expect("a selector"))
        .filter_map(|link| {
            let href = link.value().attr("href").or(link
                .value()
                .attrs()
                .find(|(name, _)| *name == "xlink:href")
                .map(|(_, value)| value))?;
            Some(href.to_owned())
        })
        .collect() // bounded: the links of one small page.
}

/// The file that a link of the specification leads to, and its anchor.
fn target(specification: &Path, href: &str) -> (PathBuf, String) {
    let (path, anchor) = href.split_once('#').unwrap_or((href, ""));
    let mut file = specification.join(path);
    if file.is_dir() {
        file.push("index.html");
    }
    (file, anchor.to_owned())
}

const SHIP: &str = "../ship/index.html#term:Ship";
const REMARK: &str = "../../iri/harbour.example_notes/#term:remark";

#[tokio::test]
async fn terms_lead_to_the_pages_that_the_website_has() -> Result<()> {
    let site = Site::build(&[]).await?;
    let page = site.page().await?;
    let properties = hrefs(
        &page,
        "table.rdf-properties td:first-child a[href]",
    );
    assert!(
        properties.iter().any(|href| href == REMARK),
        "{properties:?}"
    );
    // A known vocabulary has an official specification.
    assert!(
        properties
            .iter()
            .any(|href| href.starts_with("https://www.w3.org/TR/")),
        "{properties:?}"
    );
    let diagrams = hrefs(&page, "figure.owl-class-diagram a");
    assert!(
        diagrams.iter().any(|href| href == SHIP),
        "{diagrams:?}"
    );
    // Nothing is known about pages of the other namespace.
    for href in properties.iter().chain(&diagrams) {
        assert!(!href.contains("elsewhere.example"), "{href}");
    }
    assert!(page.html().contains("mark"));
    for href in [SHIP, REMARK] {
        let (file, anchor) = target(&site.specification(), href);
        let text = tokio::fs::read_to_string(&file).await?;
        if href == SHIP {
            assert!(
                text.contains(&format!("id=\"{anchor}\"")),
                "{href}"
            );
        } else {
            assert!(text.contains("data/ontologies/note"), "{text}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_anchors_of_terms_do_not_depend_on_their_links() -> Result<()> {
    let site = Site::build(&[]).await?;
    let page = site.page().await?;
    let ids: Vec<&str> = page
        .select(&Selector::parse("[id]").expect("a selector"))
        .filter_map(|element| element.value().attr("id"))
        .collect(); // bounded: one small page.
    for name in ["Quay", "receives"] {
        let iri = oxrdf::NamedNode::new(format!(
            "https://harbour.example/quays/{name}"
        ))?;
        for anchor in [format!("term:{name}"), format!("quay-{name}")] {
            assert!(
                ids.contains(&anchor.as_str()),
                "{iri} {anchor}: {ids:?}"
            );
        }
    }
    // Links to the terms use the short anchors.
    let short: Vec<String> = hrefs(
        &page,
        "table.rdf-properties td:last-child a[href]",
    )
    .into_iter()
    .filter(|href| href.starts_with('#'))
    .collect(); // bounded: one small page.
    assert!(!short.is_empty());
    for href in short {
        assert!(ids.contains(&&href[1..]), "{href}: {ids:?}");
    }
    Ok(())
}

/// A PDF is read apart from the website, so its links have the address of
/// the website, or are text when the build does not know it.
#[tokio::test]
async fn a_pdf_leads_to_the_address_of_the_website() -> Result<()> {
    const ADDRESS: &str = "https://harbour.example/docs/";
    for (arguments, known) in
        [(vec!["--site-url", ADDRESS], true), (Vec::new(), false)]
    {
        let site = Site::build(&arguments).await?;
        let source =
            tokio::fs::read_to_string(site.specification().join("main.typ"))
                .await?;
        for page in [
            "spec/ship/index.html#term:Ship",
            "iri/harbour.example_notes/",
        ] {
            assert_eq!(
                source.contains(&format!("{ADDRESS}{page}")),
                known,
                "{page}"
            );
        }
        for relative in ["\"../", "\"https://harbour.example/ships/Ship\""] {
            assert!(
                !source.contains(&format!("#link({relative}")),
                "{relative}"
            );
        }
        assert!(source.contains("#link(\"https://www.w3.org/TR/"));
    }
    Ok(())
}
