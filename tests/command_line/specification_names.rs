//! How the generated specification of an ontology names its terms, and where
//! its abstract comes from.
use {
    anyhow::{Context, Result},
    tokio::process::Command,
};

/// The page of the only specification of a website of `file`.
async fn specification(file: &str, text: &str) -> Result<String> {
    let root = tempfile::tempdir()?;
    tokio::fs::write(root.path().join(file), text).await?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--verbose"])
        .current_dir(root.path())
        .output()
        .await?;
    let report = String::from_utf8(result.stderr)?;
    assert!(result.status.success(), "{report}");
    let mut entries =
        tokio::fs::read_dir(root.path().join(".grapharch/output/site/spec"))
            .await?;
    let entry = entries.next_entry().await?.context("a specification")?;
    Ok(tokio::fs::read_to_string(entry.path().join("index.html")).await?)
}

/// The texts of the headings of terms, without their numbers.
fn term_headings(page: &str) -> Vec<String> {
    // bounded: the headings of one small page.
    scraper::Html::parse_document(page)
        .select(&scraper::Selector::parse("h3").expect("a selector"))
        .map(|heading| heading.text().collect::<String>())
        .filter_map(|text| {
            let (number, name) = text.trim().split_once(' ')?;
            // A quality note beneath a term has a heading without a number.
            number
                .starts_with(|first: char| first.is_ascii_digit())
                .then_some(())?;
            Some(name.trim_end_matches('§').trim().to_owned())
        })
        .collect()
}

#[tokio::test]
async fn rdf_xml_prefixes_name_the_terms() -> Result<()> {
    let page = specification(
        "kite.rdf",
        r#"<rdf:RDF
    xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
    xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#"
    xmlns:owl="http://www.w3.org/2002/07/owl#"
    xmlns:dct="http://purl.org/dc/terms/"
    xmlns:skos="http://www.w3.org/2004/02/skos/core#"
    xmlns:sm="http://www.omg.org/techprocess/ab/SpecificationMetadata/"
    xmlns:kite="https://example.org/kites/">
  <owl:Ontology rdf:about="https://example.org/kites/">
    <rdfs:label>Kites</rdfs:label>
    <dct:modified>2026-12-01</dct:modified>
    <sm:fileAbstract>All about kites and their makers.</sm:fileAbstract>
  </owl:Ontology>
  <owl:Class rdf:about="https://example.org/kites/BoxKite">
    <rdfs:label>box kite</rdfs:label>
    <skos:definition>A kite like a box.</skos:definition>
    <rdfs:isDefinedBy rdf:resource="https://example.org/kites/"/>
  </owl:Class>
</rdf:RDF>
"#,
    )
    .await?;
    assert_eq!(term_headings(&page), ["kite:BoxKite"]);
    assert!(page.contains(r#"id="kite-BoxKite""#), "{page}");
    assert!(
        page.contains(">https://example.org/kites/BoxKite<"),
        "{page}"
    );
    assert!(
        page.contains("All about kites and their makers."),
        "{page}"
    );
    assert!(!page.contains("declares no English description"));
    Ok(())
}

#[tokio::test]
async fn labels_name_the_terms_that_no_prefix_shortens() -> Result<()> {
    let page = specification(
        "kite.ttl",
        "@prefix dct: <http://purl.org/dc/terms/> .\n\
         @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
         @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
         @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
         <https://example.org/kites/> a owl:Ontology ; rdfs:label \"Kites\" ;\n\
           dct:modified \"2026-12-01\" .\n\
         <https://example.org/kites/BoxKite> a owl:Class ;\n\
           rdfs:label \"box kite\" ; skos:definition \"A kite like a box.\" ;\n\
           rdfs:isDefinedBy <https://example.org/kites/> .\n\
         <https://example.org/kites/Tail> a owl:Class ;\n\
           skos:definition \"What hangs below.\" ;\n\
           rdfs:isDefinedBy <https://example.org/kites/> .\n",
    )
    .await?;
    let mut headings = term_headings(&page);
    headings.sort();
    // A term without a label still has nothing but its IRI.
    assert_eq!(headings, [
        "box kite",
        "https://example.org/kites/Tail"
    ]);
    Ok(())
}

/// The files of an ontology don't rename terms whose namespace has a prefix,
/// so the short addresses of the terms stay.
#[tokio::test]
async fn preferred_prefixes_keep_the_short_anchors() -> Result<()> {
    let page = specification(
        "kite.ttl",
        "@prefix dcterms: <http://purl.org/dc/terms/> .\n\
         @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
         @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
         @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
         @prefix vann: <http://purl.org/vocab/vann/> .\n\
         @prefix k: <https://example.org/kites/> .\n\
         <https://example.org/kites/> a owl:Ontology ; rdfs:label \"Kites\" ;\n\
           vann:preferredNamespacePrefix \"kite\" ;\n\
           vann:preferredNamespaceUri \"https://example.org/kites/\" ;\n\
           dcterms:modified \"2026-12-01\" .\n\
         k:BoxKite a owl:Class ; rdfs:label \"box kite\" ;\n\
           skos:definition \"A kite like a box.\" ;\n\
           dcterms:source \"The kite book\" ;\n\
           rdfs:isDefinedBy <https://example.org/kites/> .\n",
    )
    .await?;
    assert_eq!(term_headings(&page), ["kite:BoxKite"]);
    assert!(page.contains(r#"id="kite-BoxKite""#), "{page}");
    assert!(page.contains("dct:source"), "{page}");
    assert!(!page.contains("dcterms:source"), "{page}");
    Ok(())
}
