//! A family's umbrella published by its hub site and referenced, not copied,
//! by every member website.
#[path = "support/http.rs"]
mod http;

use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        renderers::registry::{PublishOutcome, Publisher},
    },
    sha2::{Digest, Sha256},
    tokio::{io::AsyncWriteExt, net::TcpListener},
};

/// The hub's published umbrella document.
const HUB: &str = r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<https://hub.example/family#umbrella> a ga:Umbrella ; dct:title "Hub" ;
    ga:brandLogo <https://hub.example/family#brand> ;
    ga:headerLink <https://hub.example/family#about> ;
    ga:umbrellaMember <https://hub.example/family#tool>,
        <https://hub.example/family#guide>, <https://hub.example/family#atlas> .
<https://hub.example/family#brand> a ga:BrandMark ; dct:title "Hub" ;
    ga:wordmark "Hub" ; ga:url "https://hub.example/" ;
    ga:image "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=" .
<https://hub.example/family#about> dct:title "About" ;
    ga:url "https://hub.example/about/" ; ga:order 1 .
<https://hub.example/family#tool> a ga:UmbrellaMember ; dct:title "Tool" ;
    dct:description "The tool" ; ga:url "https://hub.example/tool/" ;
    ga:order 1 ; ga:repository <https://github.com/example/tool> .
<https://hub.example/family#guide> a ga:UmbrellaMember ; dct:title "Guide" ;
    dct:description "The guide" ; ga:url "https://hub.example/guide/" ;
    ga:order 2 ; ga:repository <https://github.com/example/guide> .
<https://hub.example/family#atlas> a ga:UmbrellaMember ; dct:title "Atlas" ;
    dct:description "The atlas" ; ga:url "https://hub.example/atlas/" ;
    ga:order 3 .
"#;

/// Serve one response to one request, like a static hub site.
async fn serve(
    body: Vec<u8>,
    status: &str,
) -> Result<(String, tokio::task::JoinHandle<Result<()>>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!(
        "http://{}/grapharch/umbrella.ttl",
        listener.local_addr()?
    );
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/turtle\r\nContent-Length: \
         {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await?;
        http::read_request_headers(&mut socket).await?;
        socket.write_all(header.as_bytes()).await?;
        socket.write_all(&body).await?;
        Ok(())
    });
    Ok((url, task))
}

/// A member website whose profile references the umbrella at `source`.
fn member(source: &str, reference: &str) -> String {
    format!(
        r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "Tool"; ga:scope <urn:scope>;
    ga:target <urn:target>; ga:repository <https://github.com/example/tool> .
<urn:scope> a ga:Scope .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>;
    ga:renderer ga:WebsiteRenderer; ga:destination "site" .
<urn:profile> a ga:Profile; ga:theme ga:EkgfProjectTheme;
    ga:umbrellaSource <urn:family-source> .
<urn:family-source> a ga:UmbrellaSource; ga:source "{source}" {reference} .
"#
    )
}

struct Site {
    root: tempfile::TempDir,
}

impl Site {
    async fn new(definitions: &str) -> Result<Self> {
        let root = tempfile::tempdir()?;
        async_fs_io::write_bytes(
            root.path().join("project.ttl"),
            definitions.as_bytes(),
        )
        .await?;
        async_fs_io::write_bytes(
            root.path().join("index.md"),
            b"---\ntitle: Home\npermalink: /\n---\n# Home\n\nHome.\n",
        )
        .await?;
        Ok(Self { root })
    }

    async fn write(&self, name: &str, content: &str) -> Result<()> {
        let path = self.root.path().join(name);
        tokio::fs::create_dir_all(path.parent().expect("a file")).await?;
        async_fs_io::write_bytes(
            self.root.path().join(name),
            content.as_bytes(),
        )
        .await?;
        Ok(())
    }

    async fn collect(&self) -> Result<website::CollectedWebsite> {
        website::collect(
            self.root.path(),
            &self.root.path().join("project.ttl"),
            "urn:project",
            "urn:target",
            2,
        )
        .await
    }

    /// Publish from an exported and reimported KG, so rendering cannot read
    /// the hub again.
    async fn publish(
        &self,
    ) -> Result<(scraper::Html, website::CollectedWebsite)> {
        let collected = self.collect().await?;
        let output = tempfile::tempdir()?;
        let archive = output.path().join("kg.nq");
        collected.dataset.export(archive.clone()).await?;
        let restored =
            grapharch::publication::core::dataset::Dataset::memory()?;
        restored.import(archive).await?;
        let PublishOutcome::Published(publication) = Publisher::new(restored)
            .with_edition(
                grapharch::publication::core::pdf_name::Edition::Default,
            )
            .render(&collected.plan, output.path())
            .await?
        else {
            panic!("publication expected")
        };
        let page =
            tokio::fs::read_to_string(publication.directory.join("index.html"))
                .await?;
        Ok((scraper::Html::parse_document(&page), collected))
    }
}

fn texts(document: &scraper::Html, selector: &str) -> Vec<String> {
    document
        .select(&scraper::Selector::parse(selector).unwrap())
        .map(|element| element.text().collect::<String>().trim().to_owned())
        .collect()
}

fn digest(text: &str) -> String { hex::encode(Sha256::digest(text.as_bytes())) }

/// The switcher lists the hub's members, not the EKGF theme's, and marks the
/// publishing project by its repository.
fn assert_hub_header(document: &scraper::Html) {
    assert_eq!(
        texts(
            document,
            "header .umbrella-projects .umbrella-project-title"
        ),
        ["Tool", "Guide", "Atlas"]
    );
    assert_eq!(
        texts(
            document,
            "header .umbrella-projects [aria-current] .umbrella-project-title"
        ),
        ["Tool"]
    );
    assert_eq!(
        texts(document, "header .umbrella-bar .umbrella-links a"),
        ["About"]
    );
    assert!(
        document
            .select(
                &scraper::Selector::parse("header.umbrella-header").unwrap()
            )
            .next()
            .is_some(),
        "the theme's two-level header presents the fetched umbrella"
    );
}

#[tokio::test]
async fn remote_umbrella_renders_the_switcher_and_records_provenance()
-> Result<()> {
    let (url, server) = serve(HUB.as_bytes().to_vec(), "200 OK").await?;
    let site = Site::new(&member(
        &url,
        &format!("; ga:contentDigest \"{}\"", digest(HUB)),
    ))
    .await?;
    let (document, collected) = site.publish().await?;
    server.await??;
    assert_hub_header(&document);
    let mut provenance = collected
        .dataset
        .select(format!(
            "SELECT ?c WHERE {{ GRAPH ?g {{ ?c \
             <https://ekgf.org/ontology/grapharch#source> \"{url}\" ; \
             <https://ekgf.org/ontology/grapharch#revision> \
             \"umbrella-source-v1:sha256:{}\" }} }} LIMIT 1",
            digest(HUB)
        ))
        .await?;
    assert!(
        provenance.next().await?.is_some(),
        "the contribution records the source URL and its SHA-256 digest"
    );
    Ok(())
}

#[tokio::test]
async fn local_umbrella_file_works_offline() -> Result<()> {
    let site = Site::new(&member(".grapharch/family/umbrella.ttl", "")).await?;
    site.write(".grapharch/family/umbrella.ttl", HUB).await?;
    let (document, _) = site.publish().await?;
    assert_hub_header(&document);
    Ok(())
}

#[tokio::test]
async fn named_umbrella_selects_one_of_several() -> Result<()> {
    let both = format!(
        "{HUB}<https://hub.example/family#other> a ga:Umbrella ; dct:title \
         \"Other\" ; ga:brandLogo <https://hub.example/family#brand> ; \
         ga:umbrellaMember <https://hub.example/family#guide> .\n"
    );
    let site = Site::new(&member(".grapharch/umbrella.ttl", "")).await?;
    site.write(".grapharch/umbrella.ttl", &both).await?;
    let error = format!(
        "{:#}",
        site.collect().await.err().expect("ambiguous")
    );
    assert!(
        error.contains("2 ga:Umbrella instances"),
        "{error}"
    );
    let site = Site::new(&member(
        ".grapharch/umbrella.ttl",
        "; ga:umbrella <https://hub.example/family#umbrella>",
    ))
    .await?;
    site.write(".grapharch/umbrella.ttl", &both).await?;
    let (document, _) = site.publish().await?;
    assert_hub_header(&document);
    Ok(())
}

#[tokio::test]
async fn pinned_digest_mismatch_fails_the_build() -> Result<()> {
    let (url, server) = serve(HUB.as_bytes().to_vec(), "200 OK").await?;
    let site = Site::new(&member(
        &url,
        &format!(
            "; ga:contentDigest \"{}\"",
            digest("an earlier umbrella")
        ),
    ))
    .await?;
    let error = format!(
        "{:#}",
        site.collect().await.err().expect("mismatch")
    );
    server.await??;
    assert!(
        error.contains("does not match the pinned"),
        "{error}"
    );
    Ok(())
}

#[tokio::test]
async fn missing_hub_document_fails_the_build() -> Result<()> {
    let (url, server) = serve(b"gone".to_vec(), "404 Not Found").await?;
    let site = Site::new(&member(&url, "")).await?;
    let error = format!("{:#}", site.collect().await.err().expect("404"));
    server.await??;
    assert!(error.contains("404"), "{error}");
    Ok(())
}

#[tokio::test]
async fn invalid_umbrella_documents_fail_the_build() -> Result<()> {
    for (case, document, expected, at_render) in [
        (
            "not Turtle",
            "not turtle".to_owned(),
            "not valid Turtle",
            false,
        ),
        (
            "no umbrella",
            HUB.replace("a ga:Umbrella ;", "a ga:BrandMark ;"),
            "declares no ga:Umbrella",
            false,
        ),
        (
            "unrelated statements",
            format!(
                "{HUB}<urn:project> <http://purl.org/dc/terms/title> \
                 \"Hijacked\" .\n"
            ),
            "no ga:Umbrella of",
            false,
        ),
        (
            "member without description",
            HUB.replace("dct:description \"The guide\" ;", ""),
            "requires dct:description",
            true,
        ),
        (
            "duplicate order",
            HUB.replace("ga:order 3", "ga:order 2"),
            "distinct ga:order",
            true,
        ),
    ] {
        let site = Site::new(&member(".grapharch/umbrella.ttl", "")).await?;
        site.write(".grapharch/umbrella.ttl", &document).await?;
        let error = if at_render {
            match site.publish().await {
                Ok(_) => panic!("invalid umbrella accepted: {case}"),
                Err(error) => format!("{error:#}"),
            }
        } else {
            match site.collect().await {
                Ok(_) => panic!("invalid umbrella accepted: {case}"),
                Err(error) => format!("{error:#}"),
            }
        };
        assert!(error.contains(expected), "{case}: {error}");
    }
    Ok(())
}

#[tokio::test]
async fn umbrella_and_umbrella_source_on_one_profile_conflict() -> Result<()> {
    let site = Site::new(
        &member(".grapharch/umbrella.ttl", "")
            .replace(
                "ga:umbrellaSource <urn:family-source>",
                "ga:umbrellaSource <urn:family-source>; ga:umbrella \
                 <https://hub.example/family#umbrella>",
            ),
    )
    .await?;
    site.write(".grapharch/umbrella.ttl", HUB).await?;
    let error = match site.publish().await {
        Ok(_) => panic!("double selection accepted"),
        Err(error) => format!("{error:#}"),
    };
    assert!(error.contains("both ga:umbrella and"), "{error}");
    Ok(())
}

#[tokio::test]
async fn umbrella_source_rejects_traversal_and_malformed_pins() -> Result<()> {
    for (reference, expected) in [
        (
            member("../.grapharch/umbrella.ttl", ""),
            "without traversal",
        ),
        (
            member(
                ".grapharch/umbrella.ttl",
                "; ga:contentDigest \"ABC\"",
            ),
            "lowercase hexadecimal",
        ),
    ] {
        let site = Site::new(&reference).await?;
        site.write(".grapharch/umbrella.ttl", HUB).await?;
        let error = format!(
            "{:#}",
            site.collect().await.err().expect("rejected")
        );
        assert!(error.contains(expected), "{error}");
    }
    Ok(())
}
