//! Every kind of source that a project can only add by configuring it.
#[path = "support/http.rs"]
mod http;

use {
    anyhow::{Context, Result},
    grapharch::app::website,
    grapharch_core::{dataset::Dataset, view::RevisionView},
    oxrdf::Term,
    std::path::Path,
    tokio::{io::AsyncWriteExt, net::TcpListener},
};

const PROJECT: &str = "urn:sources:project";
const W3C_URL: &str = "https://www.w3.org/TR/2026/WD-rdf12-n-triples-20261023/";

/// Answers one request with `status` and `body`.
async fn endpoint(
    status: &'static str,
    body: &'static str,
) -> Result<(String, tokio::task::JoinHandle<Result<()>>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/sparql", listener.local_addr()?);
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await?;
        http::read_request_headers(&mut socket).await?;
        socket
            .write_all(
                format!(
                    "HTTP/1.1 {status}\r\nContent-Type: \
                     application/n-triples\r\nContent-Length: \
                     {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await?;
        Ok(())
    });
    Ok((url, task))
}

/// A website whose project configures the collector uses `sources`.
async fn site(root: &Path, sources: &str) -> Result<Dataset> {
    std::fs::write(
        root.join("index.md"),
        "---\ntitle: Home\npermalink: /\n---\n# Home\n",
    )?;
    std::fs::write(
        root.join("project.ttl"),
        format!(
            r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix s: <urn:sources:> .
s:project a ga:Project ; dct:title "Sources" ; ga:scope s:scope ; ga:target s:website .
s:scope a ga:Scope . s:profile a ga:Profile .
s:website a ga:Target ; dct:title "Sources" ; ga:scope s:scope ; ga:profile s:profile ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "site" .
{sources}"#
        ),
    )?;
    let built = website::collect(
        root,
        &root.join("project.ttl"),
        PROJECT,
        "urn:sources:website",
        2,
    )
    .await?;
    Ok(built.dataset.clone())
}

/// How many results `pattern` has in the collected project.
async fn count(dataset: &Dataset, pattern: &str) -> Result<usize> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(PROJECT).await?,
    );
    let pattern = view.pattern(pattern, 0);
    let mut rows = dataset
        .select(format!(
            "SELECT (COUNT(*) AS ?count) WHERE {{ {pattern} }}"
        ))
        .await?;
    let row = rows.next().await?.context("a count")?;
    let Term::Literal(count) = &row["count"] else {
        anyhow::bail!("a count is a literal")
    };
    Ok(count.value().parse()?)
}

#[tokio::test]
async fn local_files_are_collected_by_the_kind_that_is_configured() -> Result<()>
{
    let root = tempfile::tempdir()?;
    let sources = root.path().join("_sources");
    std::fs::create_dir(&sources)?;
    for (name, text) in [
        ("berths.csv", "berth,depth\nA1,12\n"),
        ("tides.tsv", "station\theight\nNorth\t3\n"),
        (
            "crane.schema.json",
            r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","title":"Crane","type":"object","properties":{"reach":{"type":"number"}}}"#,
        ),
        (
            "openapi.yaml",
            "openapi: 3.1.0\ninfo:\n  title: Harbour API\n  version: \
             '1'\npaths:\n  /berths:\n    get:\n      operationId: \
             listBerths\n      responses:\n        '200':\n          \
             description: All berths\n",
        ),
        (
            "berths.rq",
            "# grapharch:subject urn:sources:berth-query\nSELECT ?berth WHERE \
             { ?berth a <urn:sources:Berth> }\n",
        ),
    ] {
        std::fs::write(sources.join(name), text)?;
    }
    let dataset = site(
        root.path(),
        r#"s:project ga:collector s:data, s:table, s:schema, s:api, s:query .
s:data a ga:CollectorUse ; ga:collectorType ga:DataFileCollector ; ga:source "_sources/berths.csv" .
s:table a ga:CollectorUse ; ga:collectorType ga:TabularFileCollector ; ga:source "_sources/tides.tsv" ;
    dct:source <https://data.example.org/tides.tsv> .
s:schema a ga:CollectorUse ; ga:collectorType ga:DataSchemaFileCollector ; ga:source "_sources/crane.schema.json" .
s:api a ga:CollectorUse ; ga:collectorType ga:ApiFileCollector ; ga:source "_sources/openapi.yaml" .
s:query a ga:CollectorUse ; ga:collectorType ga:SparqlFileCollector ; ga:source "_sources/berths.rq" .
"#,
    )
    .await?;
    for (what, pattern) in [
        ("data file", "?s ?p \"berths.csv\""),
        (
            "table",
            "?s <http://www.w3.org/ns/dcat#downloadURL> \
             <https://data.example.org/tides.tsv>",
        ),
        ("schema", "?s ?p \"Crane\""),
        ("API", "?s ?p \"Harbour API\""),
        (
            "query",
            "?s <https://ekgf.org/ontology/grapharch#subject> \
             <urn:sources:berth-query>",
        ),
    ] {
        assert!(
            count(&dataset, pattern).await? > 0,
            "the {what} was not collected"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_saved_w3c_specification_keeps_its_published_address() -> Result<()> {
    let root = tempfile::tempdir()?;
    std::fs::create_dir(root.path().join("_sources"))?;
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/w3c-rdf12-n-triples/source.html"),
        root.path().join("_sources/n-triples.html"),
    )?;
    let dataset = site(
        root.path(),
        &format!(
            r#"s:project ga:collector s:specification .
s:specification a ga:CollectorUse ; ga:collectorType ga:W3cPublishedSpecificationCollector ;
    ga:source "{W3C_URL}" ; ga:sourcePath "_sources/n-triples.html" .
"#
        ),
    )
    .await?;
    let source = "<urn:sources:specification> \
                  <https://ekgf.org/ontology/grapharch#source> ?source";
    assert_eq!(count(&dataset, source).await?, 1);
    assert!(
        count(
            &dataset,
            "?target <https://ekgf.org/ontology/grapharch#documentType> \
             <https://ekgf.org/ontology/grapharch#SpecificationDocument>"
        )
        .await? >
            0
    );
    Ok(())
}

fn endpoint_use(url: &str) -> String {
    format!(
        r#"s:project ga:collector s:endpoint .
s:endpoint a ga:CollectorUse ; ga:collectorType ga:SparqlEndpointCollector ;
    ga:source "{url}" ; ga:sourcePath "_sources/berths.rq" .
"#
    )
}

#[tokio::test]
async fn an_endpoint_adds_the_statements_it_returns() -> Result<()> {
    let root = tempfile::tempdir()?;
    std::fs::create_dir(root.path().join("_sources"))?;
    std::fs::write(
        root.path().join("_sources/berths.rq"),
        "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }",
    )?;
    let (url, server) = endpoint(
        "200 OK",
        "<urn:sources:a1> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> \
         <urn:sources:Berth> .\n",
    )
    .await?;
    let dataset = site(root.path(), &endpoint_use(&url)).await?;
    server.await??;
    assert_eq!(
        count(&dataset, "?berth a <urn:sources:Berth>").await?,
        1
    );
    Ok(())
}

#[tokio::test]
async fn an_endpoint_that_refuses_is_reported_and_left_out() -> Result<()> {
    let root = tempfile::tempdir()?;
    std::fs::create_dir(root.path().join("_sources"))?;
    std::fs::write(
        root.path().join("_sources/berths.rq"),
        "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }",
    )?;
    let (url, server) = endpoint("503 Service Unavailable", "").await?;
    let dataset = site(root.path(), &endpoint_use(&url)).await?;
    server.await??;
    assert!(
        count(
            &dataset,
            "?issue ?p <https://ekgf.org/ontology/grapharch#CollectionFailed>"
        )
        .await? >
            0
    );
    Ok(())
}

#[tokio::test]
async fn wrong_settings_name_the_problem() -> Result<()> {
    for (sources, expected) in [
        (
            r#"s:project ga:collector s:use . s:use a ga:CollectorUse ; ga:collectorType ga:DataFileCollector ; ga:source "index.md" ."#,
            "index.md is not a supported data file",
        ),
        (
            r#"s:project ga:collector s:use . s:use a ga:CollectorUse ; ga:collectorType ga:ApiFileCollector ; ga:source "index.md" ."#,
            "index.md is not a supported API source",
        ),
        (
            r#"s:project ga:collector s:use . s:use a ga:CollectorUse ; ga:collectorType ga:SparqlEndpointCollector ; ga:source "https://user:secret@data.example.org/sparql" ; ga:sourcePath "all.rq" ."#,
            "SPARQL credentials belong in the authentication configuration",
        ),
        (
            r#"s:project ga:collector s:use . s:use a ga:CollectorUse ; ga:collectorType ga:SparqlEndpointCollector ; ga:source "https://data.example.org/sparql" ; ga:sourcePath "../all.rq" ."#,
            "traversal",
        ),
    ] {
        let root = tempfile::tempdir()?;
        std::fs::write(
            root.path().join("all.rq"),
            "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }",
        )?;
        let error = match site(root.path(), sources).await {
            Ok(_) => anyhow::bail!("accepted {sources}"),
            Err(error) => format!("{error:#}"),
        };
        assert!(error.contains(expected), "{expected}: {error}");
    }
    Ok(())
}
