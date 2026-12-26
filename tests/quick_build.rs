use {anyhow::Result, tokio::process::Command};

const ONTOLOGY: &str = r#"@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<https://example.org/pets> a owl:Ontology; rdfs:label "Pets" .
<https://example.org/pets#Pet> a owl:Class; rdfs:label "Pet";
 rdfs:comment "An animal kept for company." .
"#;

#[tokio::test]
async fn repository_site_uses_the_deployed_url() -> Result<()> {
    let root = tempfile::tempdir()?;
    tokio::fs::write(root.path().join("README.md"), "# Project").await?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args([
            "build",
            "--offline",
            "--site-url",
            "https://example.org/project/",
        ])
        .current_dir(root.path())
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let site = root.path().join(".grapharch/output/site");
    let html = tokio::fs::read_to_string(site.join("index.html")).await?;
    assert!(
        html.contains(
            "rel=\"canonical\" href=\"https://example.org/project/\""
        )
    );
    let sitemap = tokio::fs::read_to_string(site.join("sitemap.xml")).await?;
    assert!(sitemap.contains("<loc>https://example.org/project/</loc>"));
    Ok(())
}

#[tokio::test]
async fn imported_site_requires_its_declared_url_to_match_deployment()
-> Result<()> {
    let root = tempfile::tempdir()?;
    tokio::fs::create_dir(root.path().join("docs")).await?;
    tokio::fs::write(root.path().join("docs/index.md"), "# Project").await?;
    let config = root.path().join("mkdocs.yml");
    tokio::fs::write(&config, "site_name: Project\n").await?;
    let canonical = "https://example.org/project/";
    let build = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
        command
            .args(["build", "--offline", "--site-url", canonical])
            .current_dir(root.path());
        command
    };
    let result = build().output().await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let site = root.path().join(".grapharch/output/site");
    let sitemap = tokio::fs::read_to_string(site.join("sitemap.xml")).await?;
    assert!(sitemap.contains(&format!("<loc>{canonical}</loc>")));
    tokio::fs::write(
        &config,
        "site_name: Project\nsite_url: https://example.org/old/\n",
    )
    .await?;
    let result = build().output().await?;
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("conflicts with"));
    Ok(())
}

#[tokio::test]
async fn ontology_file_builds_without_configuration() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("pets.ttl");
    let ontology = format!(
        "{ONTOLOGY}\n<https://example.org/pets> <http://purl.org/dc/terms/issued> \"2026-05-04\" .\n\
         <https://example.org/pets#Pet> rdfs:isDefinedBy <https://example.org/pets> ."
    );
    async_fs_io::write_bytes(&source, ontology.as_bytes()).await?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(&source)
        .arg("--output")
        .arg(root.path().join("output"))
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let html =
        tokio::fs::read_to_string(root.path().join("output/site/index.html"))
            .await?;
    assert!(html.contains("Pets"));
    assert!(html.contains("href=\"spec/pets/\">Spec</a>"));
    let specification = tokio::fs::read_to_string(
        root.path().join("output/site/spec/pets/index.html"),
    )
    .await?;
    assert!(specification.contains("An animal kept for company."));
    let data = tokio::fs::read_to_string(
        root.path()
            .join("output/site/data/ontologies/pets/index.html"),
    )
    .await?;
    assert!(data.contains("Read the specification"));
    assert!(!data.contains("An animal kept for company."));
    assert!(root.path().join("output/documentation.nq").exists());
    assert!(!html.contains("Editor's Draft"));
    Ok(())
}

#[tokio::test]
async fn plain_markdown_directory_has_titles_links_and_safe_discovery()
-> Result<()> {
    let root = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        root.path().join("README.md"),
        ("# Pet project\n\nRead the [guide](guide.md).\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.path().join("guide.md"),
        ("# Care guide\n\nGive pets fresh water.\n").as_ref(),
    )
    .await?;
    async_fs_io::create_dir(root.path().join("node_modules")).await?;
    async_fs_io::write_bytes(
        root.path().join("node_modules/broken.ttl"),
        ("not RDF").as_ref(),
    )
    .await?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .current_dir(root.path())
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = root.path().join(".grapharch/output/site");
    let html = tokio::fs::read_to_string(output.join("index.html")).await?;
    assert!(html.contains("Pet project"));
    assert!(output.join("guide/index.html").exists());
    let repeat = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .current_dir(root.path())
        .output()
        .await?;
    assert!(
        repeat.status.success(),
        "{}",
        String::from_utf8_lossy(&repeat.stderr)
    );
    Ok(())
}

#[tokio::test]
async fn invalid_config_is_not_replaced_with_defaults() -> Result<()> {
    let root = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        root.path().join("README.md"),
        ("# Project\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.path().join("grapharch.ttl"),
        ("invalid config").as_ref(),
    )
    .await?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(root.path())
        .output()
        .await?;
    assert!(!result.status.success());
    assert!(
        !String::from_utf8_lossy(&result.stderr)
            .contains("unrecognized subcommand")
    );
    Ok(())
}

#[tokio::test]
async fn shared_rdf_subjects_render_once_and_survive_source_removal()
-> Result<()> {
    use {
        grapharch::{
            app::quick_build::BuildRequest,
            registry::renderers::{PublishOutcome, Publisher},
        },
        grapharch_core::dataset::Dataset,
    };
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        source.path().join("README.md"),
        ("# Pet project\n\nRead the [reference](pets.ttl).\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("pets.ttl"),
        (ONTOLOGY).as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(source.path().join("zzduplicate.ttl"), ("<https://example.org/pets#Pet> a <http://www.w3.org/2002/07/owl#Class>; <http://www.w3.org/2000/01/rdf-schema#comment> \"Care matters.\" .").as_ref()).await?;
    let initial = output.path().join("initial");
    let request = BuildRequest {
        source:  source.path().to_owned(),
        output:  Some(initial.clone()),
        options: grapharch::app::quick_build::BuildOptions::offline(),
    };
    let (dataset, plan) = request.collect().await?;
    let PublishOutcome::Published(original) = Publisher::new(dataset.clone())
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plan, &initial)
        .await?
    else {
        panic!("published")
    };
    let before = tokio::fs::read(original.directory.join("index.html")).await?;
    let archive = output.path().join("graph.nq");
    dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plan, &output.path().join("restored"))
        .await?
    else {
        panic!("published")
    };
    assert_eq!(
        before,
        tokio::fs::read(publication.directory.join("index.html")).await?
    );
    assert!(publication.directory.join("provenance.html").exists());
    assert!(
        publication
            .directory
            .join("data/datasets/zzduplicate.ttl/index.html")
            .exists()
    );
    Ok(())
}

#[tokio::test]
async fn configured_website_keeps_explicit_destination_and_title() -> Result<()>
{
    let source = tempfile::tempdir()?;
    async_fs_io::write_bytes(source.path().join("project.ttl"), (r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "Chosen title"; ga:scope <urn:scope>; ga:target <urn:target> .
<urn:scope> a ga:Scope .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "chosen" .
<urn:profile> a ga:Profile .
"#).as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("---\ntitle: Explicit home\n---\n# Hello\n").as_ref(),
    )
    .await?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(source.path())
        .arg("--output")
        .arg(source.path().join("output"))
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(source.path().join("output/chosen/index.html").exists());
    Ok(())
}

#[tokio::test]
async fn explicit_config_is_validated_before_unconfigured_discovery_limits()
-> Result<()> {
    let source = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        source.path().join("grapharch.ttl"),
        ("invalid config").as_ref(),
    )
    .await?;
    for index in 0..257 {
        async_fs_io::write_bytes(
            source.path().join(format!("page{index}.md")),
            ("# Page").as_ref(),
        )
        .await?;
    }
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(source.path())
        .output()
        .await?;
    assert!(!result.status.success());
    assert!(
        !String::from_utf8_lossy(&result.stderr)
            .contains("exceeds 256 sources")
    );
    Ok(())
}

#[tokio::test]
async fn website_reference_compacts_dublin_core_and_renders_dates() -> Result<()>
{
    let root = tempfile::tempdir()?;
    let source = root.path().join("stamped.ttl");
    async_fs_io::write_bytes(
        &source,
        (r#"@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
@prefix dc: <http://purl.org/dc/elements/1.1/> .
<https://example.org/pets> a owl:Ontology; rdfs:label "Pets" .
<https://example.org/pets#Pet> a owl:Class; rdfs:label "Pet";
 rdfs:comment "An animal kept for company.";
 dc:date "2020-04-08T00:00:01Z"^^xsd:dateTime .
"#)
        .as_ref(),
    )
    .await?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(&source)
        .arg("--output")
        .arg(root.path().join("output"))
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut pages = vec![root.path().join("output/site")];
    let mut html = String::new();
    while let Some(directory) = pages.pop() {
        let mut entries = tokio::fs::read_dir(&directory).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if entry.file_type().await?.is_dir() {
                pages.push(path);
            } else if path.extension().is_some_and(|e| e == "html") &&
                !path.file_name().is_some_and(|n| {
                    n.to_string_lossy().starts_with("quality-issues")
                })
            {
                // The quality pages quote full IRIs by design.
                html.push_str(&tokio::fs::read_to_string(&path).await?);
            }
        }
    }
    assert!(
        html.contains("dc:date"),
        "Dublin Core name not compacted"
    );
    assert!(!html.contains("http://purl.org/dc/elements/1.1/date"));
    assert!(html.contains(
        r#"<time datetime="2020-04-08T00:00:01Z">8 April 2020, 00:00:01 UTC</time>"#
    ));
    Ok(())
}

#[tokio::test]
async fn offline_repository_retains_typst_images_and_untracked_pdf_downloads()
-> Result<()> {
    let root = tempfile::tempdir()?;
    let checkout = root.path().join("source");
    let figures = checkout.join("figures");
    async_fs_io::ensure_dir(&figures).await?;
    async_fs_io::write_bytes(
        checkout.join("README.md"),
        ("# Paper\n\n![A two-step flow](figures/flow.typ)\n\n[Read the \
          paper](paper.pdf)\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        figures.join("flow.typ"),
        ("#import \"labels.typ\": label\n#set text(font: \"Liberation \
          Sans\")\n#label")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        figures.join("labels.typ"),
        ("#let label = [Source → Site]").as_ref(),
    )
    .await?;
    for args in [
        vec!["init", "-q"],
        vec!["add", "README.md", "figures"],
        vec![
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.org",
            "commit",
            "-qm",
            "fixture",
        ],
    ] {
        let result = Command::new("git")
            .args(args)
            .current_dir(&checkout)
            .output()
            .await?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let pdf = b"%PDF-1.7\n%%EOF\n";
    async_fs_io::write_bytes(checkout.join("paper.pdf"), (pdf).as_ref())
        .await?;
    let fonts = root.path().join("fonts");
    async_fs_io::create_dir(&fonts).await?;
    async_fs_io::write_bytes(
        fonts.join("LiberationSans-Regular.ttf"),
        (include_bytes!(
            "../crates/grapharch-core/src/fonts/LiberationSans-Regular.ttf"
        ))
        .as_ref(),
    )
    .await?;
    let output = root.path().join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict", "--output"])
        .arg(&output)
        .current_dir(&checkout)
        .env_remove("GRAPHARCH_TYPST_PACKAGES")
        .env("GRAPHARCH_TYPST_FONTS", &fonts)
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let site = output.join("site");
    let html = tokio::fs::read_to_string(site.join("index.html")).await?;
    let page = scraper::Html::parse_document(&html);
    let image = page
        .select(
            &scraper::Selector::parse("img[alt='A two-step flow']").unwrap(),
        )
        .next()
        .expect("retained image");
    let svg_route = image.value().attr("src").unwrap();
    let svg = tokio::fs::read_to_string(site.join(svg_route)).await?;
    assert!(svg.contains("<use"));
    assert!(html.contains("href=\"downloads/paper.pdf\""));
    assert_eq!(
        tokio::fs::read(site.join("downloads/paper.pdf")).await?,
        pdf
    );
    let graph =
        tokio::fs::read_to_string(output.join("documentation.nq")).await?;
    assert!(graph.contains("figures/labels.typ"));
    assert!(graph.contains("sources sha256:"));
    let manifest: grapharch_render_engine::PublicationManifest =
        grapharch_yaml::from_str(
            &tokio::fs::read_to_string(site.join("manifest.yaml")).await?,
        )?;
    async_fs_io::remove_dir_all(&checkout).await?;
    async_fs_io::remove_dir_all(&fonts).await?;
    let restored = grapharch_core::dataset::Dataset::memory()?;
    restored.import(output.join("documentation.nq")).await?;
    let plan = grapharch_core::resolved_plan::ResolvedPlan {
        id:       oxrdf::NamedNode::new(manifest.plan)?,
        snapshot: oxrdf::NamedNode::new(manifest.plan_snapshot)?,
    };
    let grapharch::registry::renderers::PublishOutcome::Published(publication) =
        grapharch::registry::renderers::Publisher::new(restored)
            .with_edition(grapharch_core::pdf_name::Edition::Default)
            .render(&plan, &root.path().join("restored"))
            .await?
    else {
        panic!("restored website required")
    };
    assert_eq!(
        tokio::fs::read_to_string(publication.directory.join(svg_route))
            .await?,
        svg
    );
    assert_eq!(
        tokio::fs::read(publication.directory.join("downloads/paper.pdf"))
            .await?,
        pdf
    );
    Ok(())
}

/// Sub-builds are boxed, so the top-level build future stays small; inline
/// they made it about 18 KiB and overflowed Windows' 1 MiB main-thread stack.
#[test]
fn build_future_keeps_its_sub_builds_boxed() {
    let request = grapharch::app::quick_build::BuildRequest {
        source:  ".".into(),
        output:  Some("output".into()),
        options: grapharch::app::quick_build::BuildOptions::default(),
    };
    let size = std::mem::size_of_val(
        &request.build(grapharch_core::build_policy::BuildPolicy::default()),
    );
    assert!(size <= 2048, "the build future is {size} bytes");
}
