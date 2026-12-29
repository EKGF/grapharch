//! Which annotation properties the OWL 2 formats declare for an
//! ontology that only uses them.
use {
    super::*,
    grapharch_rdf_io::rdf::{RdfSyntax, SourceSyntax},
    oxrdf::NamedNode,
};

const PREFIXES: &str = "\
    @prefix dct: <http://purl.org/dc/terms/> .\n\
    @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
    @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
    @prefix kite: <https://example.org/kite#> .\n\
    <https://example.org/kite> a owl:Ontology .\n\
    kite:Kite a owl:Class .\n\
    kite:red a owl:NamedIndividual , kite:Kite .\n\
    kite:maker a owl:ObjectProperty .\n";

fn source(text: &str) -> OntologySource<'_> {
    OntologySource::try_new(
        text.as_bytes(),
        SourceSyntax::Rdf(RdfSyntax::Turtle),
        "https://example.org/kite",
        "kite.ttl",
    )
    .unwrap()
}

/// Publish the ontology `statements` add to, on a site that also publishes
/// `other`, where `skos:definition` is a declared annotation property, and
/// `dct:creator` and `dct:title` are customary ones.
async fn published(statements: &str, other: &str) -> Downloads {
    let mut declarations = OntologyDeclarations::with_known_annotations(
        &[NamedNode::new_unchecked(
            "http://www.w3.org/2004/02/skos/core#definition",
        )],
        &["creator", "title"].map(|name| {
            NamedNode::new_unchecked(format!("http://purl.org/dc/terms/{name}"))
        }),
    );
    let (text, other) = [statements, other]
        .map(|text| format!("{PREFIXES}{text}"))
        .into();
    for text in [&text, &other] {
        declarations.observe(&source(text)).await.unwrap();
    }
    let directory = tempfile::tempdir().unwrap();
    source(&text)
        .publish(directory.path(), &declarations)
        .await
        .unwrap()
}

/// The local names of the properties the downloads declare.
fn added(downloads: &Downloads) -> Vec<&str> {
    downloads
        .added_declarations()
        .map(|(_, properties)| properties)
        .unwrap_or_default()
        .into_iter()
        .map(|property| property.rsplit(['/', '#']).next().unwrap())
        .collect()
}

#[tokio::test]
async fn an_annotated_term_declares_the_property_also_for_individuals() {
    let downloads = published(
        "kite:Kite dct:creator \"A\" . kite:red dct:creator \"B\" .",
        "",
    )
    .await;
    assert_eq!(added(&downloads), ["creator"]);
    assert_eq!(downloads.omissions(), None);
}

#[tokio::test]
async fn a_use_on_an_individual_decides_only_for_declared_properties() {
    let downloads = published("kite:red skos:definition \"Red.\" .", "").await;
    assert_eq!(added(&downloads), ["definition"]);
    assert_eq!(downloads.omissions(), None);
    let downloads = published("kite:red dct:creator \"A\" .", "").await;
    assert_eq!(added(&downloads), Vec::<&str>::new());
}

#[tokio::test]
async fn the_value_of_an_annotation_is_annotated_too() {
    let downloads = published(
        "kite:Kite dct:creator [ dct:title \"The maker\" ] .",
        "",
    )
    .await;
    assert_eq!(added(&downloads), ["creator", "title"]);
    assert_eq!(downloads.omissions(), None);
}

#[tokio::test]
async fn a_property_another_ontology_declares_is_not_added() {
    let downloads = published(
        "kite:Kite dct:creator \"A\" .",
        "dct:creator a owl:AnnotationProperty .",
    )
    .await;
    assert_eq!(added(&downloads), Vec::<&str>::new());
    assert_eq!(downloads.omissions(), None);
}

#[tokio::test]
async fn a_property_with_a_logical_use_is_left_alone() {
    for logical in [
        "kite:Kite rdfs:subClassOf [ a owl:Restriction ; owl:onProperty \
         dct:creator ; owl:someValuesFrom kite:Kite ] .",
        "kite:maker owl:inverseOf dct:creator .",
        "kite:maker rdfs:subPropertyOf dct:creator .",
        "dct:creator rdfs:subPropertyOf kite:maker .",
    ] {
        let downloads = published(
            &format!("kite:Kite dct:creator \"A\" . {logical}"),
            "",
        )
        .await;
        assert_eq!(added(&downloads), Vec::<&str>::new(), "{logical}");
        let omissions = downloads.omissions().unwrap();
        assert!(
            omissions.contains("<http://purl.org/dc/terms/creator>"),
            "{omissions}"
        );
    }
}

#[tokio::test]
async fn a_property_that_is_not_well_known_needs_only_annotations() {
    let downloads = published(
        "<https://example.org/kite> kite:status \"Draft\" . kite:Kite \
         kite:weight \"3\" , \"4\" ; dct:creator \"A\" . kite:red kite:weight \
         \"5\" .",
        "",
    )
    .await;
    assert_eq!(added(&downloads), ["creator", "status", "weight"]);
    assert_eq!(downloads.guessed_declarations(), [
        "https://example.org/kite#status",
        "https://example.org/kite#weight",
    ]);
    assert_eq!(downloads.omissions(), None);
}

#[tokio::test]
async fn a_property_that_is_not_well_known_is_left_alone_when_in_doubt() {
    for doubt in [
        "kite:red kite:weight \"5\" .",
        "kite:Kite kite:weight \"3\" . kite:weight rdfs:domain kite:Kite .",
        "kite:Kite kite:weight \"3\" . kite:weight rdfs:range rdfs:Literal .",
        "kite:Kite kite:weight \"3\" . kite:weight a owl:FunctionalProperty .",
        "kite:Kite kite:weight \"3\" ; owl:hasKey ( kite:weight ) .",
        "kite:Kite kite:weight \"3\" . kite:maker owl:propertyChainAxiom ( \
         kite:maker kite:weight ) .",
        "kite:Kite kite:weight \"3\" . [] a owl:AllDisjointProperties ; \
         owl:members ( kite:maker kite:weight ) .",
        "kite:Kite kite:weight \"3\" ; rdfs:subClassOf [ a owl:Restriction ; \
         owl:onProperties ( kite:weight ) ; owl:allValuesFrom rdfs:Literal ] .",
        "kite:Kite kite:weight \"3\" . kite:weight rdfs:subPropertyOf \
         kite:maker .",
    ] {
        let downloads = published(doubt, "").await;
        assert_eq!(added(&downloads), Vec::<&str>::new(), "{doubt}");
        assert!(downloads.guessed_declarations().is_empty());
        let omissions = downloads.omissions().unwrap();
        assert!(
            omissions.contains("kite#weight"),
            "{doubt}: {omissions}"
        );
    }
}

#[tokio::test]
async fn the_logic_of_another_ontology_counts_too() {
    let downloads = published(
        "kite:Kite kite:weight \"3\" .",
        "kite:Heavy a owl:Class ; owl:hasKey ( kite:weight ) .",
    )
    .await;
    assert_eq!(added(&downloads), Vec::<&str>::new());
}

#[tokio::test]
async fn a_list_that_is_not_about_properties_decides_nothing() {
    let downloads = published(
        "kite:Kite kite:weight \"3\" .",
        "kite:Kite <http://www.w3.org/ns/shacl#ignoredProperties> ( \
         kite:weight ) .",
    )
    .await;
    assert_eq!(added(&downloads), ["weight"]);
}

#[tokio::test]
async fn data_without_an_ontology_says_so() {
    let directory = tempfile::tempdir().unwrap();
    let downloads =
        source("<https://example.org/a> a <https://example.org/B> .")
            .publish(directory.path(), &OntologyDeclarations::new())
            .await
            .unwrap();
    let omissions = downloads.omissions().unwrap();
    assert!(
        omissions.contains("no ontology header"),
        "{omissions}"
    );
    assert_eq!(omissions.matches("the RDF is not").count(), 1);
}

/// The downloads of `source` have its five blank nodes: one without a label,
/// two whose labels are like the ones that a reader makes, one whose label is
/// no name in XML, and one whose label is like what a writer makes of that.
async fn keeps_five_nodes_apart(source: OntologySource<'_>) {
    let directory = tempfile::tempdir().unwrap();
    let downloads = source
        .publish(directory.path(), &OntologyDeclarations::new())
        .await
        .unwrap();
    assert_eq!(downloads.omissions(), None);
    let read = async |extension: &str| {
        let file = directory.path().join(format!("kite.{extension}"));
        let written = async_fs_io::read_bounded(&file, 1 << 20).await.unwrap();
        String::from_utf8(written).unwrap()
    };
    for extension in ["ofn", "nt"] {
        let written = read(extension).await;
        // bounded: the nodes of one small document.
        let nodes = written
            .split(|c: char| c.is_whitespace() || "()".contains(c))
            .filter(|word| word.starts_with("_:"))
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(nodes.len(), 5, "{written}");
    }
    for extension in ["owx", "rdf"] {
        let written = read(extension).await;
        // bounded: as above.
        let nodes = written
            .split("nodeID=\"")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(nodes.len(), 5, "{written}");
        assert!(
            nodes.iter().all(|label| {
                !label.starts_with(|c: char| c.is_ascii_digit())
            }),
            "{written}"
        );
    }
}

#[tokio::test]
async fn unlabelled_nodes_of_turtle_stay_apart_from_labelled_ones() {
    let text = format!(
        "{PREFIXES}kite:Kite rdfs:seeAlso [ rdfs:label \"one\" ] , _:_-0 , \
         _:_-d_-0 , _:0 , _:b30 .\n_:_-0 rdfs:label \"two\" . _:_-d_-0 \
         rdfs:label \"three\" . _:0 rdfs:label \"four\" . _:b30 rdfs:label \
         \"five\" .\n"
    );
    keeps_five_nodes_apart(source(&text)).await;
}

#[tokio::test]
async fn unlabelled_nodes_of_json_ld_stay_apart_from_labelled_ones() {
    let text = r#"{
        "@context": {
            "owl": "http://www.w3.org/2002/07/owl#",
            "rdfs": "http://www.w3.org/2000/01/rdf-schema#"
        },
        "@graph": [
            { "@id": "https://example.org/kite", "@type": "owl:Ontology" },
            {
                "@id": "https://example.org/kite#Kite",
                "@type": "owl:Class",
                "rdfs:seeAlso": [
                    { "rdfs:label": "one" },
                    { "@id": "_:_-0", "rdfs:label": "two" },
                    { "@id": "_:_-d_-0", "rdfs:label": "three" },
                    { "@id": "_:0", "rdfs:label": "four" },
                    { "@id": "_:b30", "rdfs:label": "five" }
                ]
            }
        ]
    }"#;
    let source = OntologySource::try_new(
        text.as_bytes(),
        SourceSyntax::Rdf(RdfSyntax::JsonLd),
        "https://example.org/kite",
        "kite.jsonld",
    )
    .unwrap();
    keeps_five_nodes_apart(source).await;
}
