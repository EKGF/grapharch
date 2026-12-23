//! A remote RDF document whose host cannot deliver it is a source problem,
//! not a failed build: the collector records a `remote-rdf-unavailable`
//! quality issue and the build continues without its statements, unless
//! `--fail-fast` (or `--strict` at its threshold) asks otherwise.
#[path = "support/http.rs"]
mod http;

use {
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::build_policy::BuildPolicy,
    tokio::{io::AsyncWriteExt, net::TcpListener},
};

/// A dependency answering `404 Not Found` once.
async fn missing() -> Result<(String, tokio::task::JoinHandle<Result<()>>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!(
        "http://{}/vocabulary/terms.ttl",
        listener.local_addr()?
    );
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await?;
        http::read_request_headers(&mut socket).await?;
        socket
            .write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Type: \
                  text/turtle\r\nContent-Length: 0\r\nConnection: \
                  close\r\n\r\n",
            )
            .await?;
        Ok(())
    });
    Ok((url, task))
}

/// Collect and publish a website depending on the RDF document at `url`.
async fn publish(
    url: &str,
    policy: BuildPolicy,
) -> Result<(Result<PublishOutcome>, Vec<String>)> {
    let root = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        root.path().join("index.md"),
        b"---\ntitle: Home\npermalink: /\n---\n# Home\nA page.\n".as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(root.path().join("project.ttl"), format!(r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix dct:<http://purl.org/dc/terms/> .
<urn:deps:project> a ga:Project; dct:title "Dependencies"; ga:scope <urn:deps:scope>; ga:target <urn:deps:website>; ga:collector <urn:deps:remote> .
<urn:deps:scope> a ga:Scope . <urn:deps:profile> a ga:Profile .
<urn:deps:website> a ga:Target; dct:title "Dependencies"; ga:scope <urn:deps:scope>; ga:profile <urn:deps:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:deps:remote> a ga:CollectorUse; ga:collectorType ga:RdfUrlCollector; ga:source "{url}"; ga:format "text/turtle" .
"#).as_bytes()).await?;
    let built = website::collect(
        root.path(),
        &root.path().join("project.ttl"),
        "urn:deps:project",
        "urn:deps:website",
        1,
    )
    .await?;
    let mut rows = built
        .dataset
        .select(
            "SELECT DISTINCT ?message WHERE { GRAPH ?g { ?issue \
             <http://www.w3.org/ns/shacl#sourceConstraintComponent> \
             <https://ekgf.org/ontology/grapharch#RemoteRdfUnavailable> ; \
             <http://www.w3.org/ns/shacl#resultSeverity> <http://www.w3.org/ns/shacl#Violation> ; \
             <http://www.w3.org/ns/shacl#resultMessage> ?message } }"
                .into(),
        )
        .await?;
    let mut messages = Vec::new();
    while let Some(row) = rows.next().await? {
        messages.push(format!("{row:?}"));
    }
    drop(rows);
    let output = tempfile::tempdir()?;
    let outcome = Publisher::new(built.dataset.clone())
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .with_policy(policy)
        .render(&built.plan, output.path())
        .await;
    Ok((outcome, messages))
}

#[tokio::test]
async fn unreachable_remote_rdf_is_a_quality_issue_in_lenient_builds()
-> Result<()> {
    let url = "https://unreachable.invalid/vocabulary/terms.rdf";
    let (outcome, messages) = publish(url, BuildPolicy::Lenient).await?;
    assert!(
        matches!(outcome?, PublishOutcome::Published(_)),
        "the website publishes without the vocabulary"
    );
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains(url), "{messages:?}");
    Ok(())
}

#[tokio::test]
async fn failing_http_status_of_remote_rdf_is_a_quality_issue() -> Result<()> {
    let (url, server) = missing().await?;
    let (outcome, messages) = publish(&url, BuildPolicy::Lenient).await?;
    server.await??;
    assert!(matches!(outcome?, PublishOutcome::Published(_)));
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("404"), "{messages:?}");
    Ok(())
}

#[tokio::test]
async fn fail_fast_builds_stop_at_unreachable_remote_rdf() -> Result<()> {
    let (outcome, _) = publish(
        "https://unreachable.invalid/vocabulary/terms.rdf",
        BuildPolicy::FailFast,
    )
    .await?;
    let error = outcome.err().expect("fail-fast failure");
    assert!(
        format!("{error:#}").contains("remote-rdf-unavailable"),
        "{error:#}"
    );
    Ok(())
}
