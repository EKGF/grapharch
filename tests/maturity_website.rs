use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
};

#[tokio::test]
async fn native_maturity_pages_combine_retained_rdf_and_authored_sections()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let out = tempfile::tempdir()?;
    async_fs_io::ensure_dir(source.path().join("docs")).await?;
    async_fs_io::ensure_dir(
        source
            .path()
            .join("fragments/pillar/business/strategy/vision"),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        ("# Maturity\n\n[Explore](pillar/index.md)").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source
            .path()
            .join("fragments/pillar/business/strategy/vision/levels.md"),
        ("## Level 1\n\n- [ ] Shared goals are \
          recorded.\n\n[Identity](../../background-and-intro.md#\
          business-identity)")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source
            .path()
            .join("fragments/pillar/business/background-and-intro.md"),
        ("## Business identity\n\nOriginal identity guidance.").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(source.path().join("model.ttl"), (r#"
@prefix mm: <https://raw.githubusercontent.com/EKGF/ontology-maturity-model/main/maturity-model.ttl#>.
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#>.
<urn:model> a mm:Model; rdfs:label "Maturity"; mm:iriLocalName "model".
<urn:level> a mm:Level; rdfs:label "Level 1"; mm:iriLocalName "1"; mm:levelInModel <urn:model>.
<urn:pillar> a mm:Pillar; rdfs:label "Business"; mm:iriLocalName "business"; mm:pillarInModel <urn:model>.
<urn:area> a mm:CapabilityArea; rdfs:label "Strategy"; mm:iriLocalName "strategy"; mm:inPillar <urn:pillar>.
<urn:capability> a mm:Capability; rdfs:label "Vision"; mm:iriLocalName "vision"; mm:inArea <urn:area>; mm:capabilityNumber "A.1.1".
"#).as_ref()).await?;
    async_fs_io::ensure_dir(source.path().join("docs/intro")).await?;
    async_fs_io::write_bytes(
        source.path().join("docs/intro/index.md"),
        ("# Introduction").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/.pages.yaml"),
        ("nav:\n- index.md\n- intro\n").as_ref(),
    )
    .await?;
    tokio::fs::write(
        source.path().join("docs/intro/.pages.yaml"),
        "nav:\n- index.md\n- executive-summary.md\n- overview.md\n- \
         personas.md\n",
    )
    .await?;
    for (file, title) in [
        ("executive-summary.md", "Executive Summary"),
        ("overview.md", "Legacy Overview"),
        ("personas.md", "Personas"),
    ] {
        tokio::fs::write(
            source.path().join("docs/intro").join(file),
            format!("# {title}"),
        )
        .await?;
    }
    let config = source.path().join("project.ttl");
    async_fs_io::write_bytes(&config, (r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#>.
<urn:p> a ga:Project; ga:contentSource "docs"; ga:excludeSourcePath "intro/overview.md"; ga:collector <urn:rdf>, <urn:nav>; ga:documentor <urn:maturity>, <urn:overview>; ga:target <urn:t>.
<urn:nav> a ga:CollectorUse; ga:collectorType ga:DocumentationNavigationCollector; ga:source "docs"; ga:navigationProfile <urn:f>.
<urn:rdf> a ga:CollectorUse; ga:collectorType ga:RdfFileCollector; ga:source "model.ttl".
<urn:maturity> a ga:DocumentorUse; ga:documentorType ga:MaturityModelDocumentor; ga:source "fragments"; ga:route "pillar/"; ga:navigationProfile <urn:f>; ga:order 20.
<urn:overview> a ga:DocumentorUse; ga:documentorType ga:MaturityOverviewDocumentor; ga:route "intro/overview/"; ga:navigationProfile <urn:f>; ga:navigationParentPath "intro"; ga:order 5.
<urn:t> a ga:Target;ga:scope <urn:s>;ga:profile <urn:f>;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "site".
<urn:s> a ga:Scope. <urn:f> a ga:Profile; ga:layout "documentation"; ga:sidebarFollowsTab true.
"#).as_ref()).await?;
    let built =
        website::collect(source.path(), &config, "urn:p", "urn:t", 2).await?;
    let archive = out.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    if std::env::var_os("GRAPHARCH_MATURITY_PREVIEW").is_some() {
        async_fs_io::copy(&archive, "/tmp/maturity-website.nq").await?;
    }
    async_fs_io::remove_dir_all(source.path()).await?;
    let dataset = Dataset::memory()?;
    dataset.import(archive).await?;
    let PublishOutcome::Published(result) = Publisher::new(dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, out.path())
        .await?
    else {
        panic!("publication failed")
    };
    let overview = tokio::fs::read_to_string(
        result.directory.join("intro/overview/index.html"),
    )
    .await?;
    let summary = overview.find(">Executive Summary</a>").expect("summary");
    let overview_link = overview.find(">Overview</a>").expect("overview");
    let personas = overview.find(">Personas</a>").expect("personas");
    assert!(summary < overview_link && overview_link < personas);
    assert!(overview.contains("A.1.1"));
    assert!(overview.contains("Measurable ability"));
    assert!(!overview.contains("<th>Pillar</th>"));
    assert!(overview.contains("pillar/business/strategy/vision/"));
    let model =
        tokio::fs::read_to_string(result.directory.join("pillar/index.html"))
            .await?;
    assert!(model.contains("business/"));
    let parsed = scraper::Html::parse_document(&model);
    let sidebar = scraper::Selector::parse(".site-navigation a").unwrap();
    assert!(
        !parsed
            .select(&sidebar)
            .any(|link| link.text().any(|text| text == "Level 1"))
    );
    assert!(model.contains("level/1/"));
    let level = tokio::fs::read_to_string(
        result.directory.join("pillar/level/1/index.html"),
    )
    .await?;
    let parsed = scraper::Html::parse_document(&level);
    assert!(
        parsed
            .select(&sidebar)
            .any(|link| link.text().any(|text| text == "Business"))
    );
    assert!(
        !parsed
            .select(&sidebar)
            .any(|link| link.text().any(|text| text == "Level 1"))
    );
    let legacy = tokio::fs::read_to_string(
        result
            .directory
            .join("pillar/business/background-and-intro/index.html"),
    )
    .await?;
    assert!(legacy.contains("#introduction"));
    assert!(legacy.contains("location.hash"));

    let intro = scraper::Selector::parse(
        ".primary-navigation .active-section, .primary-navigation \
         [aria-current=page]",
    )
    .unwrap();
    let tab_sidebar =
        scraper::Selector::parse(".site-navigation .tab-sidebar").unwrap();
    let parsed = scraper::Html::parse_document(&overview);
    let active = parsed
        .select(&intro)
        .next()
        .expect("active Introduction tab");
    assert_eq!(active.text().collect::<String>(), "Introduction");
    let sidebar = parsed
        .select(&tab_sidebar)
        .next()
        .expect("Introduction sidebar");
    assert!(
        !sidebar.text().any(|text| text.contains("Vision")),
        "the model hierarchy belongs to the model sidebar"
    );
    let capability = tokio::fs::read_to_string(
        result
            .directory
            .join("pillar/business/strategy/vision/index.html"),
    )
    .await?;
    let parsed = scraper::Html::parse_document(&capability);
    let active = parsed.select(&intro).next().expect("active model tab");
    assert_eq!(active.text().collect::<String>(), "Maturity");
    let sidebar = parsed.select(&tab_sidebar).next().expect("model sidebar");
    assert!(sidebar.text().any(|text| text.contains("Vision")));
    assert!(!sidebar.text().any(|text| text.contains("Introduction")));
    assert!(capability.contains("A.1.1"));
    assert!(capability.contains("Shared goals are recorded"));
    assert!(capability.contains("type=\"checkbox\""));
    assert!(!capability.contains("href=\"urn:area\""));
    assert!(
        capability.contains(
            "href=\"../../../../pillar/business/strategy/#strategy\""
        ),
        "{capability}"
    );
    Ok(())
}

#[tokio::test]
async fn configured_documentors_require_a_shared_definition_iri() -> Result<()>
{
    for selector in [
        r#"ga:kind "maturity-overview""#,
        r#"ga:documentorType "maturity-overview""#,
        "ga:documentorType ga:PublicationInventoryDocumentor",
    ] {
        let source = tempfile::tempdir()?;
        async_fs_io::ensure_dir(source.path().join("docs")).await?;
        async_fs_io::write_bytes(
            source.path().join("docs/index.md"),
            ("# Home").as_ref(),
        )
        .await?;
        let config = source.path().join("project.ttl");
        async_fs_io::write_bytes(&config, (format!(r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#>.
<urn:p> a ga:Project; ga:contentSource "docs"; ga:documentor <urn:overview>; ga:target <urn:t>.
<urn:overview> a ga:DocumentorUse; {selector}; ga:route "overview/"; ga:navigationProfile <urn:f>.
<urn:t> a ga:Target;ga:scope <urn:s>;ga:profile <urn:f>;ga:renderer ga:WebsiteRenderer;ga:destination "site".
<urn:s> a ga:Scope. <urn:f> a ga:Profile; ga:layout "documentation"; ga:sidebarFollowsTab true.
"#)).as_ref()).await?;
        let failure =
            website::collect(source.path(), &config, "urn:p", "urn:t", 2)
                .await
                .err()
                .unwrap_or_else(|| {
                    panic!("{selector} must not select a documentor")
                });
        let report = format!("{failure:#}");
        assert!(
            report.contains("documentor"),
            "{selector}: {report}"
        );
    }
    Ok(())
}
