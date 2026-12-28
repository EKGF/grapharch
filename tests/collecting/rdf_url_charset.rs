//! An RDF document from a URL is read in the character set that RFC 7303
//! gives it, and an offline build reads its kept copy the same way.
use {
    anyhow::Result,
    grapharch_collectors_rdf::RdfUrl,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        network::{Network, ResponseCache},
        writer::GraphWriter,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad},
    std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        path::Path,
    },
};

const RDF_XML: &str =
    "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" \
     xmlns:e=\"urn:example:\"><rdf:Description \
     rdf:about=\"urn:example:cafe\"><e:name>Caf\u{e9}</e:name></rdf:\
     Description></rdf:RDF>";
const LATIN_1: &str = "application/rdf+xml; charset=ISO-8859-1";

fn declaring(encoding: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"{encoding}\"?>{RDF_XML}")
}

/// Every character of `text` is in ISO 8859-1.
fn latin_1(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(c).unwrap()).collect()
}

/// The URL of a document that is delivered once.
fn deliver(content_type: &str, body: Vec<u8>) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/cafe.rdf", listener.local_addr()?);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: \
         {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        while request.read_line(&mut line).unwrap() > 2 {
            line.clear();
        }
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(&body).unwrap();
    });
    Ok(url)
}

/// Whether the name in the document at `url` arrives as it was written.
async fn is_read(url: &str, network: Network) -> Result<bool> {
    let dataset = Dataset::memory()?.with_network(network);
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 4, 4 * 1024 * 1024)?;
    RdfUrl::new(
        "urn:project",
        "urn:source",
        url,
        "application/rdf+xml",
    )?
    .collect(&writer)
    .await?;
    drop(writer);
    worker.await??;
    let snapshot = dataset.snapshot_for("urn:project").await?;
    let name = Quad::new(
        NamedNode::new("urn:example:cafe")?,
        NamedNode::new("urn:example:name")?,
        Literal::new_simple_literal("Caf\u{e9}"),
        GraphName::DefaultGraph,
    );
    dataset.contains(&snapshot, name).await
}

/// The document is read online, and then offline from its kept copy.
async fn is_read_twice(
    cache: &Path,
    content_type: &str,
    body: Vec<u8>,
) -> Result<()> {
    let url = deliver(content_type, body)?;
    let responses = ResponseCache::at(cache);
    for network in [Network::online(), Network::offline()] {
        let place = if network.is_offline() {
            "offline"
        } else {
            "online"
        };
        let read = is_read(&url, network.recording(responses.clone())).await;
        assert!(
            matches!(read, Ok(true)),
            "{place}, {content_type}: {read:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_header_decides_before_the_xml_declaration() -> Result<()> {
    let cache = tempfile::tempdir()?;
    for (content_type, body) in [
        (LATIN_1, latin_1(RDF_XML)),
        (LATIN_1, latin_1(&declaring("UTF-8"))),
        (
            "application/rdf+xml; charset=utf-8",
            declaring("ISO-8859-1").into(),
        ),
    ] {
        is_read_twice(cache.path(), content_type, body).await?;
    }
    Ok(())
}

#[tokio::test]
async fn a_byte_order_mark_decides_before_the_header() -> Result<()> {
    let cache = tempfile::tempdir()?;
    let marked = format!("\u{feff}{RDF_XML}");
    is_read_twice(cache.path(), LATIN_1, marked.into()).await
}

/// A server that does not know the document is XML guesses the charset.
#[tokio::test]
async fn the_xml_declaration_decides_without_a_charset_of_rdf_xml() -> Result<()>
{
    let cache = tempfile::tempdir()?;
    for content_type in ["application/rdf+xml", "text/plain; charset=utf-8"] {
        let body = latin_1(&declaring("ISO-8859-1"));
        is_read_twice(cache.path(), content_type, body).await?;
    }
    Ok(())
}

#[tokio::test]
async fn an_unknown_charset_is_named() -> Result<()> {
    let cache = tempfile::tempdir()?;
    let url = deliver(
        "application/rdf+xml; charset=klingon-8",
        RDF_XML.into(),
    )?;
    let network = Network::online().recording(ResponseCache::at(cache.path()));
    let error = is_read(&url, network).await.unwrap_err();
    assert!(
        format!("{error:#}").contains("klingon-8"),
        "{error:#}"
    );
    Ok(())
}
