#[path = "support/recorded_images.rs"]
mod recorded_images;

use {
    anyhow::Result,
    grapharch_collectors_markdown::MarkdownFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        file_identity::testing::graph_writer,
    },
    oxrdf::Term,
};

#[tokio::test]
async fn regular_markdown_records_deduplicable_image_inputs_without_fetching_them()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 1024 * 1024)?;
    for name in ["first", "second"] {
        let path = source.path().join(format!("{name}.md"));
        std::fs::write(&path, format!("---\ntitle: {name}\ngrapharch:\n  subject: urn:page:{name}\n---\n# {name}\n\n![Shared badge](https://example.org/badge.svg)\n"))?;
        MarkdownFile::new(
            "urn:test:project",
            &format!("urn:collector:{name}"),
            path,
        )?
        .collect(&writer)
        .await?;
    }
    let revision = dataset.snapshot_for("urn:test:project").await?;
    for name in ["first", "second"] {
        MarkdownFile::new(
            "urn:test:project",
            &format!("urn:collector:{name}"),
            source.path().join(format!("{name}.md")),
        )?
        .collect(&writer)
        .await?;
    }
    assert_eq!(
        revision,
        dataset.snapshot_for("urn:test:project").await?,
        "repeated Markdown collection must preserve its source revision"
    );
    let mut rows = dataset
        .select(
            "PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT DISTINCT \
             ?fragment ?asset ?url WHERE { GRAPH ?g { ?fragment ga:reference \
             ?ref ; ga:asset ?asset . ?ref ga:asset ?asset ; ga:url ?url } } \
             ORDER BY ?fragment"
                .into(),
        )
        .await?;
    let mut assets = std::collections::HashSet::new();
    let mut count = 0;
    while let Some(row) = rows.next().await? {
        assert_eq!(
            row["url"],
            oxrdf::Literal::new_simple_literal("https://example.org/badge.svg")
                .into()
        );
        let Term::NamedNode(asset) = &row["asset"] else {
            panic!("asset identity required")
        };
        assets.insert(asset.clone());
        count += 1;
    }
    assert_eq!(
        count, 2,
        "each ordinary Markdown source must retain its image request metadata"
    );
    assert_eq!(
        assets.len(),
        1,
        "same URL must have one project-wide image identity"
    );
    // Only hosts on the allowlist of a target's profile are collected.
    let configuration = source.path().join("project.ttl");
    std::fs::write(
        &configuration,
        r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> .
<urn:test:project> ga:target <urn:test:site> . <urn:test:site> ga:profile <urn:test:profile> .
<urn:test:profile> a ga:Profile ; ga:remoteImageSource <urn:test:images> .
<urn:test:images> a ga:RemoteImageSource ; ga:hostPattern "example.org" .
"#,
    )?;
    grapharch_collectors_rdf::RdfFile::new(
        "urn:test:project",
        "urn:collector:configuration",
        configuration,
    )?
    .collect(&writer)
    .await?;
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let recorded = tempfile::tempdir()?;
    let work = grapharch_collectors_image::http_image_collectors_with_factory(
        &dataset,
        "urn:test:project",
        &|project, request| {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            recorded_images::collector(recorded.path(), project, request)
        },
    )
    .await?;
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "two pages must create one specialized image collector input"
    );
    assert_eq!(work.len(), 1);
    grapharch_core::collect_all(work, &writer, 2).await?;
    drop(writer);
    worker.await??;
    Ok(())
}

/// A published website and PDF of two pages sharing one remote image, with
/// `profile` statements about `<urn:test:profile>`.
struct Published {
    /// The two pages' HTML, read before the PDF render.
    pages:      Vec<String>,
    /// The website's image assets and their bytes.
    images:     Vec<(String, Vec<u8>)>,
    /// The PDF's Typst source.
    typst:      String,
    /// The PDF's copies of the website's image assets.
    pdf_images: Vec<Vec<u8>>,
    /// Whether a PDF was produced.
    pdf:        bool,
}

async fn publish_shared_image(profile: &str) -> Result<Published> {
    publish_shared_image_with(
        profile,
        grapharch_core::build_policy::BuildPolicy::Lenient,
    )
    .await
}

async fn publish_shared_image_with(
    profile: &str,
    policy: grapharch_core::build_policy::BuildPolicy,
) -> Result<Published> {
    publish_image_from(profile, policy, ImageHost::Recorded).await
}

/// Where the shared remote image comes from.
#[derive(Clone, Copy)]
enum ImageHost {
    /// `example.org`, answered by recorded bytes.
    Recorded,
    /// `unreachable.invalid` (RFC 6761: never resolves), fetched over the
    /// network by the default bounded HTTPS collector.
    Unreachable,
}

impl ImageHost {
    fn name(self) -> &'static str {
        match self {
            Self::Recorded => "example.org",
            Self::Unreachable => "unreachable.invalid",
        }
    }
}

async fn publish_image_from(
    profile: &str,
    policy: grapharch_core::build_policy::BuildPolicy,
    host: ImageHost,
) -> Result<Published> {
    use {
        grapharch::registry::renderers::{PublishOutcome, Publisher},
        grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    };
    let source = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    std::fs::write(
        &definitions,
        format!(
            r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> . @prefix dct:<http://purl.org/dc/terms/> .
<urn:test:project> a ga:Project ; dct:title "Recorded Markdown sources" ; ga:target <urn:test:site>, <urn:test:pdf> .
<urn:test:scope> a ga:Scope . <urn:test:profile> a ga:Profile ; ga:theme ga:ReaderTheme {profile} .
<urn:test:images> a ga:RemoteImageSource ; ga:hostPattern "{host}" .
<urn:test:site> a ga:Target ; dct:title "Recorded Markdown website" ; ga:scope <urn:test:scope> ; ga:profile <urn:test:profile> ; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer> ; ga:destination "site" .
<urn:grapharch:example-authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en ; <https://ekgf.org/ontology/grapharch#slug> "example" . <urn:test:pdf> a ga:Target ; dct:title "Recorded Markdown review" ; ga:scope <urn:test:scope> ; ga:profile <urn:test:profile> ; ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "pdf" ; ga:publisher <urn:grapharch:example-authority> ; ga:destination "review" .
"#,
            host = host.name()
        ),
    )?;
    for (name, route) in [("Home", "/"), ("Second", "/second/")] {
        std::fs::write(source.path().join(format!("{name}.md")), format!("---\ntitle: {name}\npermalink: {route}\ngrapharch:\n  subject: urn:page:{name}\n---\n# {name}\n\n![Shared recorded badge](https://{host}/badge.svg)\n", host = host.name()))?;
    }
    let built = match host {
        ImageHost::Recorded => {
            recorded_images::collect_site(
                source.path(),
                &definitions,
                "urn:test:project",
                "urn:test:site",
                2,
            )
            .await?
        },
        ImageHost::Unreachable => {
            grapharch::app::website::collect_with_asset_factory(
                source.path(),
                &definitions,
                "urn:test:project",
                "urn:test:site",
                2,
                &|project, request| {
                    Ok(std::sync::Arc::new(
                        grapharch_collectors_image::HttpImage::new(
                            project,
                            &request.url,
                        )?,
                    ))
                },
            )
            .await?
        },
    };
    let (writer, worker) = graph_writer(built.dataset.clone(), 4, 1024 * 1024)?;
    let revision = Assembler::new(built.dataset.clone())
        .assemble("urn:test:project")
        .await?;
    let pdf = TargetPlanner::new(built.dataset.clone(), revision)
        .resolve(
            "urn:test:project",
            &oxrdf::NamedNode::new("urn:test:pdf")?,
            &writer,
        )
        .await?;
    drop(writer);
    worker.await??;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    std::fs::remove_dir_all(source.path())?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let publisher = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .with_policy(policy);
    let PublishOutcome::Published(site) =
        publisher.render(&built.plan, output.path()).await?
    else {
        panic!("site required")
    };
    let pages = ["index.html", "second/index.html"]
        .into_iter()
        .map(|path| std::fs::read_to_string(site.directory.join(path)))
        .collect::<std::io::Result<Vec<_>>>()?;
    let images = site
        .manifest
        .files
        .iter()
        .filter(|path| path.starts_with("assets/"))
        .map(|path| {
            Ok((
                path.clone(),
                std::fs::read(site.directory.join(path))?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let PublishOutcome::Published(review) =
        publisher.render(&pdf, output.path()).await?
    else {
        panic!("PDF required")
    };
    let typst = std::fs::read_to_string(review.typst_source())?;
    let pdf_images = images
        .iter()
        .map(|(path, _)| std::fs::read(review.source.join(path)))
        .collect::<std::io::Result<Vec<_>>>()?;
    let pdf = std::fs::read(review.pdf().expect("published PDF edition"))?
        .starts_with(b"%PDF-");
    drop(site);
    Ok(Published { pages, images, typst, pdf_images, pdf })
}

#[tokio::test]
async fn vendored_remote_images_publish_one_retained_copy() -> Result<()> {
    let Published { pages, images, typst, pdf_images, pdf } =
        publish_shared_image(
            "; ga:remoteImageSource <urn:test:images> ; \
             ga:remoteImageDelivery \"vendor\"",
        )
        .await?;
    assert_eq!(
        images.len(),
        1,
        "shared URL must have one emitted file"
    );
    for html in &pages {
        assert!(html.contains("alt=\"Shared recorded badge\""));
        assert!(!html.contains("src=\"https://example.org/badge.svg\""));
        assert!(
            html.contains(&images[0].0),
            "page must reference the retained image route"
        );
    }
    assert_eq!(typst.matches("#image(").count(), 2);
    assert_eq!(images[0].1, pdf_images[0]);
    assert!(pdf);
    Ok(())
}

#[tokio::test]
async fn allowed_remote_images_are_linked_on_the_website_and_embedded_in_pdf()
-> Result<()> {
    let Published { pages, images, typst, pdf, .. } =
        publish_shared_image("; ga:remoteImageSource <urn:test:images>")
            .await?;
    assert!(
        pages[0].contains("src=\"https://example.org/badge.svg\""),
        "{}",
        pages[0]
    );
    assert!(
        images.is_empty(),
        "a linked image is not copied to the website"
    );
    // The PDF is complete without the network: the image is embedded.
    assert_eq!(typst.matches("#image(").count(), 2);
    assert!(pdf);
    Ok(())
}

#[tokio::test]
async fn remote_images_of_hosts_not_on_the_allowlist_are_not_loaded()
-> Result<()> {
    // A quality issue, and the image is not loaded.
    let Published { pages, typst, .. } = publish_shared_image("").await?;
    assert!(!pages[0].contains("<img"), "{}", pages[0]);
    assert!(
        pages[0].contains("Shared recorded badge"),
        "alt text remains"
    );
    assert_eq!(typst.matches("#image(").count(), 0);
    Ok(())
}

#[tokio::test]
async fn fail_fast_builds_stop_at_a_disallowed_remote_image() {
    let error = publish_shared_image_with(
        "",
        grapharch_core::build_policy::BuildPolicy::FailFast,
    )
    .await
    .err()
    .expect("fail-fast failure");
    assert!(
        format!("{error:#}")
            .contains("not on the ga:remoteImageSource allowlist"),
        "{error:#}"
    );
}

/// An allowed image host that cannot be reached is a source problem, not a
/// failed build: the issue is reported and the website still links the image.
#[tokio::test]
async fn unreachable_remote_images_are_quality_issues_in_lenient_builds()
-> Result<()> {
    let Published { pages, images, .. } = publish_image_from(
        "; ga:remoteImageSource <urn:test:images>",
        grapharch_core::build_policy::BuildPolicy::Lenient,
        ImageHost::Unreachable,
    )
    .await?;
    assert!(
        pages[0].contains("src=\"https://unreachable.invalid/badge.svg\""),
        "the website still links the image: {}",
        pages[0]
    );
    assert!(images.is_empty(), "nothing was fetched to copy");
    Ok(())
}

#[tokio::test]
async fn fail_fast_builds_stop_at_an_unreachable_remote_image() {
    let error = publish_image_from(
        "; ga:remoteImageSource <urn:test:images>",
        grapharch_core::build_policy::BuildPolicy::FailFast,
        ImageHost::Unreachable,
    )
    .await
    .err()
    .expect("fail-fast failure");
    assert!(
        format!("{error:#}").contains("remote-image-unavailable"),
        "{error:#}"
    );
}

#[tokio::test]
async fn regular_markdown_never_requests_non_https_images() -> Result<()> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("unsafe.md");
    std::fs::write(
        &path,
        "![Unsafe image](http://example.org/unsafe.svg)",
    )?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    MarkdownFile::new("urn:test:project", "urn:test:collector", path)?
        .collect(&writer)
        .await?;
    let requests =
        grapharch_collectors_image::http_image_collectors_with_factory(
            &dataset,
            "urn:test:project",
            &|_, request| panic!("{} was requested", request.url),
        )
        .await?;
    assert!(requests.is_empty());
    drop(writer);
    worker.await??;
    Ok(())
}
