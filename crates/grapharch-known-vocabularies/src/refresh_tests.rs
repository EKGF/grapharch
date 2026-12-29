use {
    super::*,
    std::io::{Read, Write as _},
};

/// A server for `count` requests that only has `/new.ttl`.
fn serve(count: usize) -> std::io::Result<String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    std::thread::spawn(move || {
        for stream in listener.incoming().take(count) {
            let mut stream = stream.expect("a request");
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).expect("the request");
                request.push(byte[0]);
            }
            let (status, body) = if request.starts_with(b"GET /new.ttl ") {
                (
                    "200 OK",
                    "<https://example.org/new#> a \
                     <http://www.w3.org/2002/07/owl#Ontology> .",
                )
            } else {
                ("404 Not Found", "")
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: \
                 text/turtle\r\nContent-Length: {}\r\nConnection: \
                 close\r\n\r\n{body}",
                body.len()
            )
            .expect("the answer");
        }
    });
    Ok(base)
}

fn vocabulary(name: &str, base: &str) -> String {
    format!(
        "kv:{name} a ga:KnownVocabulary ; rdfs:label \"{name}\" ;
    ga:knownOntology \
         <https://example.org/{name}#> ;
    vann:preferredNamespaceUri \"https://example.org/{name}#\" \
         ;
    vann:preferredNamespacePrefix \"{name}\" ;
    ga:specificationDocument \
         <https://example.org/{name}/> ;
    dct:publisher kv:publisher ; dct:license \
         <https://example.org/licence> ;
    ga:knownVersion kv:{name}-main .
kv:{name}-main owl:versionInfo \"main\" ; ga:distribution kv:{name}-ttl .
kv:{name}-ttl ga:retrievedFrom <{base}/{name}.ttl> .\n"
    )
}

/// The first entry is gone. The refresh reads the others, keeps what was
/// recorded of it, and names it.
#[tokio::test]
async fn an_entry_that_is_gone_does_not_stop_the_refresh() -> Result<()> {
    let base = serve(4)?;
    let directory = tempfile::tempdir()?;
    let descriptions = directory.path().join("descriptions.ttl");
    let digests = directory.path().join("digests.ttl");
    std::fs::write(
        &descriptions,
        format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix kv: <https://ekgf.org/ontology/grapharch/known-vocabulary/> \
             .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> \
             .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix vann: \
             <http://purl.org/vocab/vann/> .
kv:publisher rdfs:label \"Publisher\" .\n{}{}",
            vocabulary("gone", &base),
            vocabulary("new", &base)
        ),
    )?;
    let recorded = format!("sha256:{}", "a".repeat(64));
    std::fs::write(
        &digests,
        format!(
            "<https://ekgf.org/ontology/grapharch/known-vocabulary/gone-ttl> \
             <https://ekgf.org/ontology/grapharch#canonicalHash> \
             \"{recorded}\" ; \
             <https://ekgf.org/ontology/grapharch#termDigests> \
             \"Old=0123456789abcdef\" ."
        ),
    )?;

    let first = refresh(&descriptions, &digests).await?;
    assert_eq!(first.changed, [format!("{base}/new.ttl")]);
    assert_eq!(first.unavailable.len(), 1, "{first}");
    assert!(first.unavailable[0].starts_with(&format!("{base}/gone.ttl: ")));
    assert!(!first.is_unchanged());
    assert!(
        first.to_string().contains("Not available:\n  "),
        "{first}"
    );
    let written = std::fs::read_to_string(&digests)?;
    assert!(written.contains(&recorded), "{written}");
    assert!(
        written.contains("Old=0123456789abcdef"),
        "{written}"
    );
    assert!(
        written.contains("known-vocabulary/new-ttl>"),
        "{written}"
    );

    let second = refresh(&descriptions, &digests).await?;
    assert!(second.changed.is_empty(), "{second}");
    assert_eq!(std::fs::read_to_string(&digests)?, written);
    Ok(())
}
