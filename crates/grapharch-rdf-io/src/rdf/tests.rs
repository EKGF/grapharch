use {
    super::*,
    std::{collections::BTreeSet, num::NonZeroUsize, path::Path},
};

const BASE: &str = "https://example.org/doc";

const TURTLE: &str = r#"@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<https://example.org/o> a owl:Ontology .
<https://example.org/o#A> a owl:Class ; rdfs:label "A"@en ;
  rdfs:subClassOf <https://example.org/o#B> .
<https://example.org/o#B> a owl:Class ; rdfs:comment "B" .
"#;

const NTRIPLES: &str = r#"<https://example.org/o> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://www.w3.org/2002/07/owl#Ontology> .
<https://example.org/o#A> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://www.w3.org/2002/07/owl#Class> .
<https://example.org/o#A> <http://www.w3.org/2000/01/rdf-schema#label> "A"@en .
<https://example.org/o#A> <http://www.w3.org/2000/01/rdf-schema#subClassOf> <https://example.org/o#B> .
<https://example.org/o#B> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://www.w3.org/2002/07/owl#Class> .
<https://example.org/o#B> <http://www.w3.org/2000/01/rdf-schema#comment> "B" .
"#;

const RDF_XML: &str = r#"<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
         xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#"
         xmlns:owl="http://www.w3.org/2002/07/owl#">
  <owl:Ontology rdf:about="https://example.org/o"/>
  <owl:Class rdf:about="https://example.org/o#A">
    <rdfs:label xml:lang="en">A</rdfs:label>
    <rdfs:subClassOf rdf:resource="https://example.org/o#B"/>
  </owl:Class>
  <owl:Class rdf:about="https://example.org/o#B">
    <rdfs:comment>B</rdfs:comment>
  </owl:Class>
</rdf:RDF>
"#;

const JSON_LD: &str = r#"{
  "@context": {
    "owl": "http://www.w3.org/2002/07/owl#",
    "rdfs": "http://www.w3.org/2000/01/rdf-schema#"
  },
  "@graph": [
    {"@id": "https://example.org/o", "@type": "owl:Ontology"},
    {"@id": "https://example.org/o#A", "@type": "owl:Class",
     "rdfs:label": {"@value": "A", "@language": "en"},
     "rdfs:subClassOf": {"@id": "https://example.org/o#B"}},
    {"@id": "https://example.org/o#B", "@type": "owl:Class",
     "rdfs:comment": "B"}
  ]
}"#;

const HTML: &str = r#"<!DOCTYPE html>
<html lang="en" prefix="owl: http://www.w3.org/2002/07/owl#">
<head><title>o</title></head>
<body>
  <div about="https://example.org/o" typeof="owl:Ontology"></div>
  <div about="https://example.org/o#A" typeof="owl:Class">
    <span property="rdfs:label" lang="en">A</span>
    <a rel="rdfs:subClassOf" href="https://example.org/o#B">B</a>
  </div>
  <div about="https://example.org/o#B" typeof="owl:Class">
    <span property="rdfs:comment" lang="">B</span>
  </div>
</body>
</html>
"#;

async fn read(text: &str, syntax: RdfSyntax) -> BTreeSet<String> {
    let mut reader = QuadReader::new(
        text.as_bytes(),
        syntax,
        BASE,
        ReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap()),
    )
    .unwrap();
    let mut quads = BTreeSet::new();
    while let Some(quad) = reader.next_quad().await.unwrap() {
        quads.insert(quad.to_string());
    }
    quads
}

#[tokio::test]
async fn every_syntax_reads_the_same_graph() {
    let expected = read(NTRIPLES, RdfSyntax::NTriples).await;
    assert_eq!(expected.len(), 6);
    assert_eq!(read(NTRIPLES, RdfSyntax::NQuads).await, expected);
    assert_eq!(read(TURTLE, RdfSyntax::Turtle).await, expected);
    assert_eq!(read(TURTLE, RdfSyntax::TriG).await, expected);
    assert_eq!(read(TURTLE, RdfSyntax::N3).await, expected);
    assert_eq!(read(RDF_XML, RdfSyntax::RdfXml).await, expected);
    assert_eq!(read(JSON_LD, RdfSyntax::JsonLd).await, expected);
    let html = read(HTML, RdfSyntax::HtmlRdfa).await;
    for quad in &expected {
        assert!(
            html.contains(quad),
            "HTML+RDFa misses {quad}: {html:?}"
        );
    }
}

#[tokio::test]
async fn an_xml_literal_has_only_the_namespaces_it_uses() {
    let text = r#"<rdf:RDF
        xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
        xmlns:ex="https://example.org/v#">
        <rdf:Description rdf:about="https://example.org/berth">
        <ex:note rdf:parseType="Literal"><b id="x" class="y">Deep</b></ex:note>
        </rdf:Description></rdf:RDF>"#;
    let read = read(text, RdfSyntax::RdfXml).await;
    assert_eq!(read.len(), 1, "{read:?}");
    let statement = read.first().expect("one statement");
    assert!(
        statement.contains(r#"<b class=\"y\" id=\"x\">Deep</b>"#),
        "{statement}"
    );
}

#[tokio::test]
async fn invalid_documents_are_document_errors() {
    let mut reader = QuadReader::new(
        "<https://example.org/s> <https://example.org/p> .".as_bytes(),
        RdfSyntax::Turtle,
        BASE,
        ReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap()),
    )
    .unwrap();
    let error = reader.next_quad().await.unwrap_err();
    assert!(error.is_document_error(), "{error}");
}

#[test]
fn detection_sniffs_ambiguous_extensions() {
    let detect = |name: &str, text: &str| {
        SourceSyntax::detect(
            Path::new(name),
            &Head::from_bytes(text.as_bytes()),
        )
    };
    assert_eq!(
        detect("o.owl", RDF_XML),
        Some(SourceSyntax::Rdf(RdfSyntax::RdfXml))
    );
    assert_eq!(
        detect(
            "o.owl",
            r#"<?xml version="1.0"?><Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="https://example.org/o"/>"#
        ),
        Some(SourceSyntax::Owl(OwlSyntax::OwlXml))
    );
    assert_eq!(
        detect("o.owl", "Prefix(:=<https://example.org/o#>)\nOntology(<https://example.org/o>)"),
        Some(SourceSyntax::Owl(OwlSyntax::Functional))
    );
    assert_eq!(
        detect("o.owl", "Prefix: : <https://example.org/o#>\nOntology: <https://example.org/o>"),
        Some(SourceSyntax::Owl(OwlSyntax::Manchester))
    );
    assert_eq!(
        detect("o.owl", TURTLE),
        Some(SourceSyntax::Rdf(RdfSyntax::Turtle))
    );
    assert_eq!(
        detect("o.json", JSON_LD),
        Some(SourceSyntax::Rdf(RdfSyntax::JsonLd))
    );
    assert_eq!(detect("o.json", "{\"a\": 1}"), None);
    assert_eq!(
        detect("o.ttl", TURTLE),
        Some(SourceSyntax::Rdf(RdfSyntax::Turtle))
    );
    assert_eq!(
        detect("o.html", HTML),
        Some(SourceSyntax::Rdf(RdfSyntax::HtmlRdfa))
    );
    assert_eq!(
        detect(
            "o.html",
            r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"></html>"#
        ),
        Some(SourceSyntax::Rdf(RdfSyntax::XhtmlRdfa))
    );
    assert_eq!(
        detect("o.ofn", ""),
        Some(SourceSyntax::Owl(OwlSyntax::Functional))
    );
    assert_eq!(
        detect("data", TURTLE),
        Some(SourceSyntax::Rdf(RdfSyntax::Turtle))
    );
}

#[test]
fn the_first_json_value_decides_the_owl_json_form() {
    let detect = |name: &str, text: &str| {
        SourceSyntax::detect(
            Path::new(name),
            &Head::from_bytes(text.as_bytes()),
        )
    };
    let lines = "{\"owlJson\":\"1\",\"annotations\":[{\"Annotation\":[\"rdfs:\
                 label\",{\"Literal\":[\"axioms \\\" \
                 }\"]}]}]}\n{\"Class\":\":A\"}\n";
    let pretty = "{\"owlJson\":\"1\",\"axioms\":[]}";
    for name in ["o.owj", "o.owjl", "o.owl", "o.json", "o"] {
        assert_eq!(
            detect(name, lines),
            Some(SourceSyntax::Owl(OwlSyntax::OwlJsonLines)),
            "{name}"
        );
        assert_eq!(
            detect(name, pretty),
            Some(SourceSyntax::Owl(OwlSyntax::OwlJson)),
            "{name}"
        );
    }
    let long = format!(
        "{{\n  \"owlJson\": \"1\",\n  \"ontology\": \"<https://example.org/{}>\"",
        "o".repeat(Head::BYTES)
    );
    assert_eq!(
        detect("o.owl", &long),
        Some(SourceSyntax::Owl(OwlSyntax::OwlJson))
    );
    assert_eq!(detect("o.json", "{\"a\":1}"), None);
}

#[tokio::test]
async fn a_failure_is_at_the_line_that_the_parser_reached() {
    let long = "x".repeat(9000);
    for (text, line) in [
        ("<urn:a> <urn:b> .\n", 1),
        (
            "<urn:a> <urn:b> <urn:c> .\n\n<urn:a> <urn:b> .",
            3,
        ),
        // A line longer than one read of the parser counts once.
        (
            &format!("<urn:a> <urn:b> \"{long}\" .\n<urn:a> .\n<urn:a> .\n"),
            2,
        ),
        // Nor do the valid lines after it count.
        (
            &format!(
                "<urn:a> <urn:b> <urn:c> .\n<urn:a> <urn:b> .\n{}",
                "<urn:a> <urn:b> <urn:c> .\n".repeat(40)
            ),
            2,
        ),
    ] {
        let found = FailedLine::of(
            text.as_bytes(),
            RdfSyntax::Turtle,
            "https://example.org/",
            ReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap()),
        )
        .await
        .unwrap();
        // The parser may read one line ahead of the one it rejects.
        assert!(
            (line..=line + 1).contains(&found),
            "{found}, not {line}"
        );
    }
}

#[tokio::test]
async fn a_statement_is_found_on_its_line() {
    let turtle = "@prefix d: <http://purl.org/dc/terms/> .\n<urn:a> d:title \
                  \"One\"@en\n  ,\n  \"Two\"@en ; d:description \
                  \"\"\"First\nsecond\"\"\"\n  .\n<urn:b> d:title \"Two\"@en \
                  .\n";
    let statement = |subject: &str, predicate: &str, text: oxrdf::Literal| {
        WantedStatement {
            subject:   oxrdf::NamedNode::new_unchecked(subject),
            predicate: oxrdf::NamedNode::new_unchecked(format!(
                "http://purl.org/dc/terms/{predicate}"
            )),
            object:    text.into(),
        }
    };
    let english = |text: &str| {
        oxrdf::Literal::new_language_tagged_literal(text, "en").unwrap()
    };
    let found = StatementLines::of(
        turtle.as_bytes(),
        RdfSyntax::Turtle,
        "https://example.org/",
        ReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap()),
        &[
            statement("urn:a", "title", english("Two")),
            statement("urn:a", "title", english("One")),
            statement(
                "urn:a",
                "description",
                oxrdf::Literal::new_simple_literal("First\nsecond"),
            ),
            statement("urn:b", "title", english("Two")),
            statement("urn:b", "title", english("One")),
        ],
    )
    .await
    .unwrap();
    assert_eq!(found, [Some(4), Some(2), Some(4), Some(7), None]);
}

#[tokio::test]
async fn a_text_on_two_lines_of_a_json_document_has_no_certain_line() {
    let json = "[\n{\"@id\": \"urn:a\", \"urn:p\": \"One\"},\n{\"@id\": \
                \"urn:b\", \"urn:p\": \"Two\"},\n{\"@id\": \"urn:c\", \
                \"urn:p\": \"Two\"}\n]\n";
    let statement = |subject: &str, text: &str| {
        WantedStatement {
            subject:   oxrdf::NamedNode::new_unchecked(subject),
            predicate: oxrdf::NamedNode::new_unchecked("urn:p"),
            object:    oxrdf::Literal::new_simple_literal(text).into(),
        }
    };
    let found = StatementLines::of(
        json.as_bytes(),
        RdfSyntax::JsonLd,
        "https://example.org/",
        ReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap()),
        &[statement("urn:a", "One"), statement("urn:b", "Two")],
    )
    .await
    .unwrap();
    assert_eq!(found, [Some(2), None]);
}

#[tokio::test]
async fn a_statement_is_found_where_its_subject_is_named_before() {
    let turtle =
        include_str!("../../../../tests/fixtures/publication/projects.ttl");
    let named = |name: &str| {
        oxrdf::NamedNode::new_unchecked(format!("urn:example:{name}"))
    };
    let property = |name: &str| {
        oxrdf::NamedNode::new_unchecked(format!(
            "https://ekgf.org/ontology/grapharch#{name}"
        ))
    };
    let order = |subject: &str, number: i32| {
        WantedStatement {
            subject:   named(subject),
            predicate: property("order"),
            object:    oxrdf::Literal::from(number).into(),
        }
    };
    let found = StatementLines::of(
        turtle.as_bytes(),
        RdfSyntax::Turtle,
        "https://example.org/",
        ReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap()),
        &[
            order("spec-intro", 1),
            order("reader-intro", 3),
            order("pdf-intro", 2),
            WantedStatement {
                subject:   named("spec-profile"),
                predicate: property("placement"),
                object:    named("spec-intro").into(),
            },
        ],
    )
    .await
    .unwrap();
    assert_eq!(found, [Some(21), Some(22), Some(23), Some(18)]);
}

#[tokio::test]
async fn windows_line_endings_and_a_long_line_keep_the_line_numbers() {
    let long = "<urn:a> <urn:b> <urn:c> . ".repeat(20_000);
    let bounds = ReadBounds::for_document(NonZeroUsize::new(1 << 22).unwrap());
    for end in ["\n", "\r\n"] {
        let valid = [
            "@prefix e: <urn:example:> .",
            &long,
            "e:list e:has e:one .",
            "e:one a e:Item ;",
            "  e:order 1 .",
            "e:two a e:Item ;",
            "  e:order 1 .",
            &long,
        ]
        .join(end);
        let order = |subject: &str| {
            WantedStatement {
                subject:   oxrdf::NamedNode::new_unchecked(subject),
                predicate: oxrdf::NamedNode::new_unchecked("urn:example:order"),
                object:    oxrdf::Literal::from(1).into(),
            }
        };
        let found = StatementLines::of(
            valid.as_bytes(),
            RdfSyntax::Turtle,
            "https://example.org/",
            bounds,
            &[order("urn:example:one"), order("urn:example:two")],
        )
        .await
        .unwrap();
        assert_eq!(found, [Some(5), Some(7)], "{end:?}");

        let invalid = [&long, "<urn:a> <urn:b> .", &long, &long].join(end);
        let found = FailedLine::of(
            invalid.as_bytes(),
            RdfSyntax::Turtle,
            "https://example.org/",
            bounds,
        )
        .await
        .unwrap();
        assert_eq!(found, 2, "{end:?}");
    }
}
