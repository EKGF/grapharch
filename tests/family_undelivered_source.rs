//! A family whose registered member could not be read says which source was
//! lost and why. The member's absence alone looks like a wrong registration,
//! or like a source the build mislaid.
#[path = "support/http.rs"]
mod http;

use {
    anyhow::Result,
    grapharch::app::ontology_family::{
        FamilySource,
        RdfUrlFamilyCollector,
        collect,
        collect_from,
    },
    grapharch_core::{dataset::Dataset, network::Network},
    std::path::Path,
    tokio::{io::AsyncWriteExt, net::TcpListener},
};

const PROJECT: &str = "urn:harbour:project";
const TARGET: &str = "urn:harbour:specification";
const DEFINITIONS: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix gov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix pub: <https://ekgf.org/ontology/artifact-publication#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<urn:harbour:project> a ga:Project ; dct:title "Harbour" ; ga:target <urn:harbour:specification> .
<urn:harbour:scope> a ga:Scope .
<urn:harbour:profile> a ga:Profile ; pub:publishesFamily <urn:harbour:family> .
<urn:harbour:family> a gov:Family ; rdfs:label "Harbour" .
<urn:harbour:specification> a ga:Target ; dct:title "Harbour" ; dct:description "Two ontologies." ;
    ga:scope <urn:harbour:scope> ; ga:profile <urn:harbour:profile> ;
    ga:renderer ga:SpecificationPagesRenderer ; ga:destination "specification" .
<https://example.org/berth/> gov:inFamily <urn:harbour:family> .
<https://example.org/crane/> gov:inFamily <urn:harbour:family> .
"#;

fn ontology(name: &str) -> String {
    format!(
        "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
         @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
         @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
         <https://example.org/{name}/> a owl:Ontology ; rdfs:label \
         \"{name}\"@en ; rdfs:comment \"About a {name}.\"@en ; sh:declare [ \
         sh:prefix \"{name}\" ; sh:namespace \
         \"https://example.org/{name}/\" ] .\n"
    )
}

/// The answer of a host that delivers `body`.
fn delivered(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/turtle\r\nContent-Length: \
         {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Why the family is not published when its host delivers the berth ontology
/// and gives `crane` as the answer for the crane.
async fn failure_with(crane: String) -> Result<String> {
    let directory = tempfile::tempdir()?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let server = tokio::spawn(async move {
        for answer in [delivered(&ontology("berth")), crane] {
            let (mut socket, _) = listener.accept().await?;
            http::read_request_headers(&mut socket).await?;
            socket.write_all(answer.as_bytes()).await?;
        }
        anyhow::Ok(())
    });
    let documents = ["berth", "crane"].map(|name| {
        RdfUrlFamilyCollector {
            url:        format!("{origin}/{name}.ttl"),
            media_type: "text/turtle".into(),
            copy:       None,
        }
    });
    let error = collect_from(
        Dataset::memory()?.with_network(Network::online()),
        FamilySource::RdfUrls(&documents),
        &definitions(directory.path()).await?,
        PROJECT,
        TARGET,
        1,
    )
    .await
    .err()
    .expect("a family without one of its members is not published");
    server.await??;
    let message = format!("{error:#}");
    assert!(
        message.contains(
            "<https://example.org/crane/> has no loaded ontology source"
        ),
        "{message}"
    );
    Ok(message)
}

async fn definitions(directory: &Path) -> Result<std::path::PathBuf> {
    let path = directory.join("project.ttl");
    async_fs_io::write_bytes(&path, DEFINITIONS.as_bytes()).await?;
    Ok(path)
}

#[tokio::test]
async fn a_member_its_host_did_not_deliver_is_explained() -> Result<()> {
    let message = failure_with(
        "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: \
         close\r\n\r\n"
            .into(),
    )
    .await?;
    assert!(message.contains("/crane.ttl"), "{message}");
    assert!(
        message.contains("the rate limit of 127.0.0.1"),
        "{message}"
    );
    Ok(())
}

/// A delivered document that is wrong fails its collector, which leaves the
/// source out with a `collection-failed` issue.
#[tokio::test]
async fn a_member_whose_collector_failed_is_explained() -> Result<()> {
    let message =
        failure_with(delivered("<https://example.org/crane/> a")).await?;
    assert!(
        message.contains("This source is left out"),
        "{message}"
    );
    Ok(())
}

#[tokio::test]
async fn a_member_that_does_not_parse_is_explained() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let sources = directory.path().join("sources");
    async_fs_io::ensure_dir(&sources).await?;
    async_fs_io::write_bytes(
        sources.join("berth.ttl"),
        ontology("berth").as_bytes(),
    )
    .await?;
    async_fs_io::write_bytes(
        sources.join("crane.ttl"),
        b"<https://example.org/crane/> a".as_ref(),
    )
    .await?;
    let error = collect(
        &sources,
        &definitions(directory.path()).await?,
        PROJECT,
        TARGET,
        1,
    )
    .await
    .err()
    .expect("a family without one of its members is not published");
    let message = format!("{error:#}");
    assert!(
        message.contains("has no loaded ontology source"),
        "{message}"
    );
    assert!(
        message.contains("the file is skipped"),
        "{message}"
    );
    Ok(())
}
