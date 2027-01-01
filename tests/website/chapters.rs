//! A zero-configuration website groups its pages into the chapters
//! Documentation, Code, Data and Repository, in that order. A chapter is
//! classified by RDF facts on its pages, never by route; each chapter with
//! content has a header tab, a landing page and its own sidebar, and a chapter
//! without content is omitted.
use {
    crate::site_fixture,
    anyhow::Result,
    scraper::Selector,
    site_fixture::{
        build,
        build_in_place,
        current_tab,
        overview,
        page,
        sidebar,
        tabs,
        texts,
    },
};

#[tokio::test]
async fn code_and_data_show_all_chapters_in_order() -> Result<()> {
    let built = build("code-and-data").await?;
    let site = built.site();
    let home = page(&site, "");
    assert_eq!(tabs(&home), [
        "Documentation",
        "Code",
        "Data",
        "Repository",
        "Quality"
    ]);
    assert_eq!(current_tab(&home), ["Documentation"]);
    let guide = page(&site, "docs/guide");
    assert_eq!(current_tab(&guide), ["Documentation"]);
    let guides = sidebar(&guide);
    assert!(guides.contains("Guide"), "{guides}");
    for foreign in ["Modules", "Data Elements", "Berth number"] {
        assert!(
            !guides.contains(foreign),
            "documentation sidebar lists {foreign}: {guides}"
        );
    }

    let code = page(&site, "code");
    assert_eq!(current_tab(&code), ["Code"]);
    assert_eq!(texts(&code, "main h1"), ["Code"]);
    let rows = overview(&code);
    // The fixture's crate is publishable, so Deliverables precedes Modules.
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        (rows[0].0.as_str(), rows[0].1.as_str()),
        ("Deliverables", "1")
    );
    assert!(
        rows[0].2.ends_with("code/deliverables/"),
        "{rows:?}"
    );
    assert_eq!(rows[1].0, "Modules");
    assert_eq!(rows[1].1, "2");
    assert!(rows[1].2.ends_with("code/modules/"), "{rows:?}");
    let modules = page(&site, "code/modules");
    assert_eq!(current_tab(&modules), ["Code"]);
    let code_sidebar = sidebar(&modules);
    assert!(code_sidebar.contains("Modules"), "{code_sidebar}");
    assert!(!code_sidebar.contains("Guide"), "{code_sidebar}");

    let data = page(&site, "data");
    assert_eq!(current_tab(&data), ["Data"]);
    assert_eq!(texts(&data, "main h1"), ["Data"]);
    // The data element catalogue is itself a data file, so Datasets comes
    // first, in catalogue order.
    let rows = overview(&data);
    let counts: Vec<_> = rows
        .iter()
        .map(|row| (row.0.as_str(), row.1.as_str()))
        .collect();
    // The term and the column of the element are things of their own.
    assert_eq!(counts, [
        ("Datasets", "1"),
        ("Things", "2"),
        ("Data Elements", "1")
    ]);
    assert!(rows[2].2.ends_with("data/elements/"), "{rows:?}");
    let elements = page(&site, "data/elements");
    assert_eq!(current_tab(&elements), ["Data"]);
    let data_sidebar = sidebar(&elements);
    assert!(
        data_sidebar.contains("Data Elements"),
        "{data_sidebar}"
    );
    assert!(
        data_sidebar.contains("Berth number"),
        "{data_sidebar}"
    );
    assert!(
        !data_sidebar.contains("Modules"),
        "{data_sidebar}"
    );

    let repository = page(&site, "repository");
    assert_eq!(current_tab(&repository), ["Repository"]);
    let topics: Vec<_> =
        overview(&repository).into_iter().map(|row| row.0).collect();
    assert!(
        topics.contains(&"Releases".to_owned()),
        "{topics:?}"
    );
    assert!(
        topics.contains(&"Licensing & copyright".to_owned()),
        "{topics:?}"
    );
    assert!(
        texts(&home, ".repository-tabs a")
            .iter()
            .zip(home.select(&Selector::parse(".repository-tabs a").unwrap()))
            .all(|(label, link)| {
                let href = link.value().attr("href").unwrap();
                match label.as_str() {
                    "Documentation" => href.is_empty(),
                    "Code" => href == "code/",
                    "Data" => href == "data/",
                    "Quality" => href == "quality-issues-overview.html",
                    _ => href == "repository/",
                }
            }),
        "chapter tabs must lead to their landing pages"
    );
    Ok(())
}

#[tokio::test]
async fn a_documentation_only_repository_omits_empty_chapters() -> Result<()> {
    let built = build("docs-only").await?;
    let site = built.site();
    let home = page(&site, "");
    assert_eq!(tabs(&home), ["Documentation", "Repository"]);
    for empty in ["code", "data"] {
        assert!(
            !site.join(empty).exists(),
            "an empty {empty} chapter was published"
        );
    }
    Ok(())
}

/// The default command a user runs, inside the repository, takes the same
/// chapter pipeline: landing pages exist and the tabs lead to them.
#[tokio::test]
async fn a_plain_build_of_the_current_directory_publishes_chapter_landings()
-> Result<()> {
    let built = build_in_place("code-and-data").await?;
    let site = built.site();
    for landing in ["code", "data", "repository"] {
        assert!(
            site.join(landing).join("index.html").is_file(),
            "{landing} landing page missing"
        );
    }
    let home = page(&site, "");
    let hrefs: Vec<_> = home
        .select(&Selector::parse(".repository-tabs a").unwrap())
        .filter_map(|link| link.value().attr("href"))
        .collect();
    assert_eq!(hrefs, [
        "",
        "code/",
        "data/",
        "repository/",
        "quality-issues-overview.html"
    ]);
    Ok(())
}

/// A sidebar heading names a real grouping: never a generic placeholder and
/// never the current chapter, which the tab already shows.
#[tokio::test]
async fn sidebar_headings_name_real_groupings_only() -> Result<()> {
    let flat = build("docs-only").await?;
    let guide = page(&flat.site(), "docs/guide");
    assert!(
        texts(&guide, ".repository-sidebar .sidebar-heading").is_empty(),
        "a flat set of pages has no heading"
    );
    let folders = build("docs-folders").await?;
    let introduction = page(&folders.site(), "docs/introduction");
    assert_eq!(
        texts(
            &introduction,
            ".repository-sidebar .sidebar-heading"
        ),
        ["Operations", "Reference"]
    );
    let mooring = page(&folders.site(), "docs/operations/mooring");
    assert!(sidebar(&mooring).contains("Pilotage"));
    let chapters = build("code-and-data").await?;
    let elements = page(&chapters.site(), "data/elements");
    assert_eq!(
        texts(&elements, ".repository-sidebar .sidebar-heading"),
        ["Datasets", "Things", "Data Elements"]
    );
    let modules = page(&chapters.site(), "code/modules");
    assert_eq!(
        texts(&modules, ".repository-sidebar .sidebar-heading"),
        ["Deliverables", "Modules"]
    );
    Ok(())
}

#[tokio::test]
async fn architecture_decisions_have_one_documentation_sidebar_group()
-> Result<()> {
    let (root, source) = site_fixture::prepare("docs-only")?;
    for (path, body) in [
        (
            "docs/adr/0001-store.md",
            "# ADR 0001: Storage\n\nRead the [guide](../guide.md).\n",
        ),
        (
            "docs/architecture/decisions/0002-api.md",
            "# ADR 0002: API\n\nUse the existing API.\n",
        ),
        (
            "notes/adr-0003-network.md",
            "# ADR 0003: Network\n\nUse the internal network.\n",
        ),
        (
            "docs/2026-history.md",
            "# Project history\n\nThe team records ADRs.\n",
        ),
    ] {
        let output = source.join(path);
        async_fs_io::ensure_dir(output.parent().unwrap()).await?;
        async_fs_io::write_bytes(output, (body).as_ref()).await?;
    }
    let built = site_fixture::build_prepared(root, source).await?;
    let site = built.site();
    let guide = page(&site, "docs/guide");
    let headings =
        Selector::parse(".repository-sidebar .sidebar-heading").unwrap();
    let heading = guide
        .select(&headings)
        .find(|group| group.text().collect::<String>() == "ADRs")
        .expect("one ADR group under Documentation");
    let nav = heading
        .next_siblings()
        .find_map(scraper::ElementRef::wrap)
        .expect("ADR navigation");
    let links: Vec<_> = nav
        .select(&Selector::parse("a").unwrap())
        .map(|a| a.value().attr("href").unwrap())
        .collect();
    assert_eq!(links, [
        "../../docs/adr/0001-store/",
        "../../docs/architecture/decisions/0002-api/",
        "../../notes/adr-0003-network/"
    ]);
    assert!(!nav.text().collect::<String>().contains("Project history"));
    let decision = page(&site, "docs/adr/0001-store");
    assert_eq!(current_tab(&decision), ["Documentation"]);
    let anchors = Selector::parse("main a").unwrap();
    let guide_link = decision
        .select(&anchors)
        .find(|link| link.text().collect::<String>() == "guide")
        .expect("authored guide link");
    let base = url::Url::parse("https://example.org/docs/adr/0001-store/")?;
    assert_eq!(
        base.join(guide_link.value().attr("href").unwrap())?.path(),
        "/docs/guide/"
    );
    let index = page(&site, "adrs");
    assert_eq!(texts(&index, "main h1"), ["ADRs"]);
    assert_eq!(texts(&index, "main li a"), [
        "ADR 0001: Storage",
        "ADR 0002: API",
        "ADR 0003: Network"
    ]);
    let manifest: grapharch_render_engine::PublicationManifest =
        grapharch_yaml::from_str(
            &tokio::fs::read_to_string(site.join("manifest.yaml")).await?,
        )?;
    let restored = grapharch_core::dataset::Dataset::memory()?;
    restored
        .import(built.output.join("documentation.nq"))
        .await?;
    async_fs_io::remove_dir_all(&built.source).await?;
    let plan = grapharch_core::resolved_plan::ResolvedPlan {
        id:       oxrdf::NamedNode::new(manifest.plan)?,
        snapshot: oxrdf::NamedNode::new(manifest.plan_snapshot)?,
    };
    let grapharch::registry::renderers::PublishOutcome::Published(replayed) =
        grapharch::registry::renderers::Publisher::new(restored)
            .with_edition(grapharch_core::pdf_name::Edition::Default)
            .render(&plan, &built.output.join("restored"))
            .await?
    else {
        panic!("restored website required");
    };
    assert_eq!(
        texts(&page(&replayed.directory, "adrs"), "main li a"),
        texts(&index, "main li a")
    );
    Ok(())
}
