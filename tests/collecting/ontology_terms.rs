//! Which subjects of an ontology its specification documents, and which
//! follow on its page in Data, so that no subject is on neither.
use {
    crate::site_fixture::{Built, harbour, page, texts},
    anyhow::Result,
};

const PREFIXES: &str = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
     @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
     @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
     @prefix dct: <http://purl.org/dc/terms/> .\n\
     @prefix ex: <https://example.org/harbour/> .\n\
     ex: a owl:Ontology ; rdfs:label \"Harbour ontology\" ; \
     dct:modified \"2026-05-04\" .\n\
     ex:Ship a owl:Class ; rdfs:label \"seagoing ship\" ; \
     rdfs:isDefinedBy ex: .\n";

async fn built(statements: &str) -> Result<Built> {
    harbour(&[(
        "ontology/harbour.ttl",
        &format!("{PREFIXES}{statements}"),
    )])
    .await
}

/// The headings of the ontology's specification and of its page in Data.
fn headings(built: &Built) -> [String; 2] {
    ["spec/harbour", "data/ontologies/harbour"].map(|route| {
        texts(
            &page(&built.site(), route),
            "main h2, main h3, main h4",
        )
        .join("\n")
    })
}

#[tokio::test]
async fn the_specification_has_the_terms_that_name_no_ontology() -> Result<()> {
    let built = built(
        "ex:Berth a owl:Class ; rdfs:label \"mooring berth\" .\nex:moorsAt a \
         owl:ObjectProperty ; rdfs:label \"moors at\" .\nex:hasDraught a \
         owl:DatatypeProperty ; rdfs:label \"has draught\" .\n",
    )
    .await?;
    let [specification, data] = headings(&built);
    for name in ["Ship", "Berth", "moorsAt", "hasDraught"] {
        assert!(
            specification.contains(name),
            "{name} is in the specification: {specification}"
        );
        assert!(
            !data.contains(name),
            "{name} is documented once: {data}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_page_has_what_the_specification_leaves_out() -> Result<()> {
    let built = built(
        "<https://example.org/fleet/Tug> a owl:Class ; rdfs:label \"harbour \
         tug\" .\nex:remark a owl:AnnotationProperty ; rdfs:label \"remark\" \
         .\nex:seaCloud a owl:NamedIndividual , ex:Ship ; rdfs:label \"Sea \
         Cloud\" .\nskos:definition a owl:AnnotationProperty .\n",
    )
    .await?;
    let [specification, data] = headings(&built);
    for name in ["harbour tug", "remark"] {
        assert!(
            data.contains(name),
            "{name} is on the page: {data}"
        );
        assert!(!specification.contains(name), "{specification}");
    }
    assert!(!data.contains("seagoing ship"), "{data}");
    // An individual has a page of its own, which the ontology's page lists.
    let site = built.site();
    let links = texts(&page(&site, "data/ontologies/harbour"), "main a");
    assert!(
        links.contains(&"Sea Cloud".to_owned()),
        "{links:?}"
    );
    assert_eq!(
        texts(&page(&site, "ship/sea-cloud"), "main h1"),
        ["Sea Cloud"]
    );
    assert!(
        !specification.contains("Sea Cloud"),
        "{specification}"
    );
    // The declaration of another vocabulary's term says nothing about it.
    assert!(!data.contains("definition"), "{data}");
    Ok(())
}

/// OWL 2 allows a class that is also a property; the build must not stop.
#[tokio::test]
async fn a_term_of_two_kinds_is_documented_once() -> Result<()> {
    let built = built(
        "ex:Mooring a owl:Class , owl:ObjectProperty ; rdfs:label \"mooring \
         line\" ; rdfs:isDefinedBy ex: .\n",
    )
    .await?;
    let [specification, data] = headings(&built);
    assert_eq!(
        specification.matches("Mooring").count(),
        1,
        "{specification}"
    );
    assert!(!data.contains("mooring line"), "{data}");
    Ok(())
}
