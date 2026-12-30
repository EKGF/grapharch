//! Documents held in memory, the prefixes they declare, and dataset
//! statements written back.
use {
    super::*,
    oxigraph::store::Store,
    oxrdf::{GraphName, NamedNode, Quad},
    std::collections::BTreeSet,
};

const BASE: &str = "https://example.org/doc";

fn texts(quads: &[Quad]) -> BTreeSet<String> {
    quads.iter().map(ToString::to_string).collect()
}

fn declared(prefixes: &Prefixes) -> Vec<(&str, &str)> {
    prefixes.iter().collect()
}

#[tokio::test]
async fn every_syntax_with_prefixes_reports_them() -> anyhow::Result<()> {
    for (syntax, text) in [
        (
            RdfSyntax::Turtle,
            "@prefix a: <urn:a:> . PREFIX b: <urn:b:> a:s a:p b:o .",
        ),
        (
            RdfSyntax::TriG,
            "@prefix a: <urn:a:> . PREFIX b: <urn:b:> a:g { a:s a:p b:o }",
        ),
        (
            RdfSyntax::N3,
            "@prefix a: <urn:a:> . @prefix b: <urn:b:> . a:s a:p b:o .",
        ),
        (
            RdfSyntax::JsonLd,
            r#"{"@context": {"a": "urn:a:", "b": "urn:b:"},
                "@id": "a:s", "a:p": {"@id": "b:o"}}"#,
        ),
    ] {
        let mut reader =
            RdfDocument::new(text.as_bytes(), syntax, BASE).reader()?;
        while reader.next_quad().await?.is_some() {}
        let prefixes = reader.prefixes();
        let mut declared = declared(&prefixes);
        declared.sort_unstable();
        assert_eq!(
            declared,
            [("a", "urn:a:"), ("b", "urn:b:")],
            "{syntax}"
        );
    }
    Ok(())
}

/// The document is smaller than what its reader counts for the prefixes.
#[tokio::test]
async fn a_small_rdf_xml_document_reports_its_prefixes() -> anyhow::Result<()> {
    let text = r#"<r:RDF xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
        xmlns:a="urn:a:" xmlns:b="urn:b:"/>"#;
    let mut reader =
        RdfDocument::new(text.as_bytes(), RdfSyntax::RdfXml, BASE).reader()?;
    while reader.next_quad().await?.is_some() {}
    assert_eq!(declared(&reader.prefixes()), [
        ("r", "http://www.w3.org/1999/02/22-rdf-syntax-ns#"),
        ("a", "urn:a:"),
        ("b", "urn:b:"),
    ]);
    Ok(())
}

#[tokio::test]
async fn prefixes_before_an_error_are_reported() -> anyhow::Result<()> {
    for syntax in [RdfSyntax::Turtle, RdfSyntax::N3] {
        let text = "@prefix a: <urn:a:> . a:s a:p ] .";
        let mut reader =
            RdfDocument::new(text.as_bytes(), syntax, BASE).reader()?;
        let error = reader.next_quad().await.unwrap_err();
        assert!(error.is_document_error(), "{error}");
        assert_eq!(declared(&reader.prefixes()), [("a", "urn:a:")]);
    }
    Ok(())
}

#[test]
fn the_first_binding_of_a_prefix_stays() {
    let mut prefixes = Prefixes::default();
    prefixes.declare("a", "urn:one:");
    let mut other = Prefixes::default();
    other.declare("a", "urn:two:");
    other.declare("b", "urn:b:");
    prefixes.extend(&other);
    assert_eq!(declared(&prefixes), [
        ("a", "urn:one:"),
        ("b", "urn:b:")
    ]);
}

#[tokio::test]
async fn n3_and_turtle_read_the_same_rdf() -> anyhow::Result<()> {
    let text = r#"@prefix : <#> . @base <http://example.org/b/> .
        <a> a :C ; :p ( 1 "x"@en [ :q _:n ] ) , 1.5 , 2e0 , true .
        _:n :r "007"^^:hex , """a "quoted"
        line""" ."#;
    let mut read = Vec::new();
    for syntax in [RdfSyntax::Turtle, RdfSyntax::N3] {
        let quads = RdfDocument::new(text.as_bytes(), syntax, BASE)
            .quads()
            .await?;
        let mut dataset = quads.into_iter().collect::<oxrdf::Dataset>();
        dataset
            .canonicalize(oxrdf::dataset::CanonicalizationAlgorithm::Unstable);
        read.push(dataset);
    }
    assert_eq!(read[0].len(), 14);
    assert_eq!(read[0], read[1]);
    Ok(())
}

/// N3 gives the empty prefix a meaning of its own, in the base that is in
/// force where it is used.
#[tokio::test]
async fn an_undeclared_empty_prefix_in_n3_follows_the_base()
-> anyhow::Result<()> {
    let text = ":s :p :o . @base <https://example.org/pier> . :s :p :o .";
    let quads = RdfDocument::new(text.as_bytes(), RdfSyntax::N3, BASE)
        .quads()
        .await?;
    let subjects: Vec<_> =
        quads.iter().map(|quad| quad.subject.to_string()).collect();
    assert_eq!(subjects, [
        "<https://example.org/doc#s>",
        "<https://example.org/pier#s>"
    ]);
    Ok(())
}

#[tokio::test]
async fn n3_beyond_rdf_is_a_document_error() -> anyhow::Result<()> {
    for text in [
        "?x <urn:p> <urn:o> .",
        "<urn:s> ?p <urn:o> .",
        "<urn:s> <urn:p> ?o .",
        "\"literal\" <urn:p> <urn:o> .",
        "<urn:a> <urn:says> { <urn:s> <urn:p> <urn:o> } .",
        "{ <urn:s> <urn:p> <urn:o> } => { <urn:s> <urn:q> <urn:o> } .",
        "<urn:s> <urn:p> {} .",
        "@forAll <urn:x> . <urn:s> <urn:p> <urn:o> .",
    ] {
        let error = RdfDocument::new(text.as_bytes(), RdfSyntax::N3, BASE)
            .quads()
            .await
            .unwrap_err();
        assert!(error.is_document_error(), "{text}: {error}");
    }
    Ok(())
}

#[tokio::test]
async fn loaded_documents_keep_their_blank_nodes_apart() -> anyhow::Result<()> {
    let store = Store::new()?;
    let text = "_:same <urn:p> [ <urn:q> 1 ] .";
    for base in ["urn:one", "urn:two"] {
        RdfDocument::turtle(text, base).load(&store).await?;
    }
    assert_eq!(store.len()?, 4);
    // The same document under the same base is the same graph.
    RdfDocument::turtle(text, "urn:one").load(&store).await?;
    assert_eq!(store.len()?, 4);
    let invalid = RdfDocument::turtle("<urn:s> <urn:p> 1 . x", "urn:three");
    assert!(invalid.load(&store).await.is_err());
    assert_eq!(
        store.len()?,
        4,
        "an invalid document adds nothing"
    );
    Ok(())
}

#[tokio::test]
async fn dataset_statements_read_back_from_every_written_syntax()
-> anyhow::Result<()> {
    let text = r#"@prefix ex: <https://example.org/v#> .
        ex:s a ex:Class ; ex:label "Chat"@fr-BE , "tab	quote\" \\ €" ;
          ex:size 1 , 2.50 , true ; ex:link <https://example.org/doc/x> ."#;
    let source = RdfDocument::turtle(text, BASE);
    let mut reader = source.reader()?;
    let mut quads = Vec::new();
    while let Some(quad) = reader.next_quad().await? {
        quads.push(quad);
    }
    let prefixes = reader.prefixes();
    for syntax in [
        RdfSyntax::NTriples,
        RdfSyntax::NQuads,
        RdfSyntax::Turtle,
        RdfSyntax::TriG,
        RdfSyntax::RdfXml,
        RdfSyntax::JsonLd,
    ] {
        let mut writer =
            DatasetWriter::new(Vec::new(), syntax, &prefixes).await?;
        for quad in &quads {
            writer.write(quad).await?;
        }
        let bytes = writer.finish().await?;
        let read = RdfDocument::new(&bytes, syntax, BASE).quads().await?;
        assert_eq!(texts(&read), texts(&quads), "{syntax}");
        let text = String::from_utf8(bytes)?;
        assert!(
            !text.to_ascii_uppercase().contains("VERSION \"1.2\""),
            "{syntax} announces RDF 1.2: {text}"
        );
        if matches!(
            syntax,
            RdfSyntax::Turtle | RdfSyntax::TriG | RdfSyntax::RdfXml
        ) {
            assert!(text.contains("ex:Class"), "{syntax}: {text}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn line_syntaxes_keep_blank_node_labels() -> anyhow::Result<()> {
    let quad = Quad::new(
        oxrdf::BlankNode::new("label1")?,
        NamedNode::new("urn:p")?,
        oxrdf::BlankNode::new("label2")?,
        GraphName::DefaultGraph,
    );
    let mut writer = DatasetWriter::new(
        Vec::new(),
        RdfSyntax::NTriples,
        &Prefixes::default(),
    )
    .await?;
    writer.write(&quad).await?;
    assert_eq!(
        writer.finish().await?,
        b"_:label1 <urn:p> _:label2 .\n"
    );
    Ok(())
}

#[tokio::test]
async fn json_ld_describes_a_subject_once() -> anyhow::Result<()> {
    let quads = RdfDocument::new(
        b"<urn:s> a <urn:A> ; <urn:p> <urn:1>, <urn:2> ; <urn:q> 3 .",
        RdfSyntax::Turtle,
        BASE,
    )
    .quads()
    .await?;
    let mut writer = DatasetWriter::new(
        Vec::new(),
        RdfSyntax::JsonLd,
        &Prefixes::default(),
    )
    .await?;
    for quad in &quads {
        writer.write(quad).await?;
    }
    let text = String::from_utf8(writer.finish().await?)?;
    assert_eq!(text.matches("\"urn:s\"").count(), 1, "{text}");
    Ok(())
}
