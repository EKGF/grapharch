//! The `Content-Type` of a SPARQL endpoint decides how its answer is read.
use {
    anyhow::Result,
    grapharch_collectors_rdf::{SparqlEndpointSource, SparqlSourceConfig},
    grapharch_core::{
        Collector,
        dataset::Dataset,
        network::Network,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad},
    std::{
        io::{Read, Write},
        net::TcpListener,
    },
};

const RDF_XML: &str =
    "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" \
     xmlns:e=\"urn:example:\"><rdf:Description \
     rdf:about=\"urn:example:cafe\"><e:name>Caf\u{e9}</e:name></rdf:\
     Description></rdf:RDF>";
const TURTLE: &str = "<urn:example:cafe> <urn:example:name> \"Caf\u{e9}\" .";

/// An endpoint that gives every request the same answer.
fn endpoint(content_type: &str, body: Vec<u8>) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/sparql", listener.local_addr()?);
    let mut answer = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: \
         {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    answer.extend(body);
    std::thread::spawn(move || {
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            // The query is the end of the request.
            while !request.ends_with(b"}") {
                match connection.read(&mut chunk).unwrap() {
                    0 => break,
                    read => request.extend_from_slice(&chunk[..read]),
                }
            }
            connection.write_all(&answer).unwrap();
        }
    });
    Ok(address)
}

/// Whether the name in the answer arrives as it was written.
async fn is_read(content_type: &str, body: Vec<u8>) -> Result<bool> {
    let dataset = Dataset::memory()?.with_network(Network::online());
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 4, 4 * 1024 * 1024)?;
    SparqlEndpointSource::new(
        "urn:project",
        "urn:source",
        SparqlSourceConfig::public(
            endpoint(content_type, body)?,
            "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }".to_owned(),
        ),
    )?
    .collect(&writer)
    .await?;
    let snapshot = dataset.snapshot_for("urn:project").await?;
    let name = Quad::new(
        NamedNode::new("urn:example:cafe")?,
        NamedNode::new("urn:example:name")?,
        Literal::new_simple_literal("Caf\u{e9}"),
        GraphName::DefaultGraph,
    );
    let read = dataset.contains(&snapshot, name).await?;
    drop(writer);
    worker.await??;
    Ok(read)
}

/// Every character of `text` is in ISO 8859-1.
fn latin_1(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(c).unwrap()).collect()
}

#[tokio::test]
async fn rdf_xml_is_read_in_the_charset_of_the_header() -> Result<()> {
    assert!(
        is_read(
            "application/rdf+xml; charset=ISO-8859-1",
            latin_1(RDF_XML)
        )
        .await?
    );
    assert!(is_read("application/rdf+xml", RDF_XML.into()).await?);
    Ok(())
}

/// By RFC 7303 a byte order mark outranks the header, and the header outranks
/// the XML declaration.
#[tokio::test]
async fn rdf_xml_follows_rfc_7303_when_they_disagree() -> Result<()> {
    let declaring = |encoding: &str| {
        format!("<?xml version=\"1.0\" encoding=\"{encoding}\"?>{RDF_XML}")
    };
    let latin_1_header = "application/rdf+xml; charset=ISO-8859-1";
    assert!(is_read(latin_1_header, latin_1(&declaring("UTF-8"))).await?);
    assert!(
        is_read(
            "application/rdf+xml; charset=utf-8",
            declaring("ISO-8859-1").into()
        )
        .await?
    );
    assert!(
        is_read(
            latin_1_header,
            format!("\u{feff}{RDF_XML}").into()
        )
        .await?
    );
    // Without a charset in the header, the declaration decides.
    assert!(
        is_read(
            "application/rdf+xml",
            latin_1(&declaring("ISO-8859-1"))
        )
        .await?
    );
    Ok(())
}

#[tokio::test]
async fn an_unknown_charset_is_named() -> Result<()> {
    let error = is_read(
        "application/rdf+xml; charset=klingon-8",
        RDF_XML.into(),
    )
    .await
    .unwrap_err();
    assert!(
        format!("{error:#}").contains("klingon-8"),
        "{error:#}"
    );
    Ok(())
}

/// Turtle is UTF-8, also behind a server that adds its default charset.
#[tokio::test]
async fn turtle_is_utf_8_whatever_the_header_says() -> Result<()> {
    assert!(is_read("text/turtle; charset=ISO-8859-1", TURTLE.into()).await?);
    Ok(())
}
