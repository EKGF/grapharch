//! Every content model adapts to one left-sidebar presentation contract.
#[path = "support/site_fixture.rs"]
mod site_fixture;
use {anyhow::Result, scraper::Selector};

#[tokio::test]
async fn documentation_code_data_and_repository_share_sidebar_rows()
-> Result<()> {
    let built = site_fixture::build("code-and-data").await?;
    let sidebar_selector = Selector::parse(".site-navigation").unwrap();
    let rows = Selector::parse("nav li").unwrap();
    let lists = Selector::parse("nav > ul").unwrap();
    for route in [
        "docs/guide",
        "code/modules",
        "code/deliverables",
        "data/elements",
        "repository",
    ] {
        let page = site_fixture::page(&built.site(), route);
        let sidebar = page
            .select(&sidebar_selector)
            .next()
            .expect("left navigation rail");
        assert!(
            sidebar.select(&rows).next().is_some(),
            "{route} must exercise real rows"
        );
        for row in sidebar.select(&rows) {
            assert!(
                row.value().classes().any(|class| class == "sidebar-item"),
                "{route}: {}",
                row.html()
            );
        }
        for list in sidebar.select(&lists) {
            assert!(
                list.value().classes().any(|class| class == "sidebar-tree"),
                "{route}: {}",
                list.html()
            );
        }
    }
    let css = tokio::fs::read_to_string(built.site().join("style.css")).await?;
    assert!(
        !css.contains(".site-navigation>details>nav>ul>li"),
        "wrapper depth must not select row styling"
    );
    assert!(css.contains(".sidebar-tree>.sidebar-item"));
    assert!(css.contains(
        "--sidebar-content-inset:var(--documentation-content-inset)"
    ));
    assert!(css.contains("--repository-content-inset:56px"));
    assert!(css.contains("padding:var(--repository-content-inset) 24px"));
    Ok(())
}

/// Each titled sidebar group is a branch like any other: it collapses and
/// keeps its open state by a stable identity. Without a script it starts
/// collapsed, except the first group and the group of the current page.
#[tokio::test]
async fn sidebar_groups_collapse_like_branches() -> Result<()> {
    let built = site_fixture::build("code-and-data").await?;
    let groups = Selector::parse(".site-navigation .sidebar-group").unwrap();
    let heading = Selector::parse(":scope > summary.sidebar-heading").unwrap();
    let tree = Selector::parse(":scope > nav > ul.sidebar-tree").unwrap();
    let current = Selector::parse("[aria-current]").unwrap();
    let (mut seen, mut collapsed) = (0, 0);
    for route in [
        "data/elements",
        "code/modules",
        "code/deliverables",
        "docs/guide",
    ] {
        let page = site_fixture::page(&built.site(), route);
        for (index, group) in page.select(&groups).enumerate() {
            seen += 1;
            let element = group.value();
            assert_eq!(
                element.name(),
                "details",
                "{route}: {}",
                group.html()
            );
            assert!(
                element.attr("data-id").is_some_and(|id| !id.is_empty()),
                "{route}: {}",
                group.html()
            );
            assert!(group.select(&heading).next().is_some(), "{route}");
            assert!(group.select(&tree).next().is_some(), "{route}");
            let expected =
                index == 0 || group.select(&current).next().is_some();
            assert_eq!(
                element.attr("open").is_some(),
                expected,
                "{route} group {index}: {}",
                group.html()
            );
            collapsed += usize::from(!expected);
        }
    }
    assert!(seen > 0, "the fixture must render sidebar groups");
    assert!(
        collapsed > 0,
        "the fixture must render a collapsed group"
    );
    let script = Selector::parse("script").unwrap();
    let page = site_fixture::page(&built.site(), "data/elements");
    let scripts: String = page
        .select(&script)
        .map(|script| script.inner_html())
        .collect();
    // Branches outside the first tree are restored too, the group of the
    // current page stays open, and print expands every group.
    assert!(scripts.contains("sidebar.querySelectorAll('details[data-id]')"));
    assert!(scripts.contains("containsCurrent"));
    assert!(scripts.contains("beforeprint"));
    Ok(())
}

/// A repository of two folders with an index page, each a titled group, and
/// a home page with the given front matter.
async fn build_harbour(home: &str) -> Result<site_fixture::Built> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    let home = format!("{home}# Harbour\n\nThe harbour guide.\n");
    for (path, text) in [
        ("README.md", home.as_str()),
        (
            "docs/berths/README.md",
            "---\nnav_order: 1\n---\n# Berths\n\nWhere ships moor.\n",
        ),
        (
            "docs/berths/plan.md",
            "# Berth plan\n\nWho moors when.\n",
        ),
        (
            "docs/cranes/README.md",
            "---\nnav_order: 2\n---\n# Cranes\n\nWhat lifts cargo.\n",
        ),
        (
            "docs/cranes/lift.md",
            "# Lifting\n\nHow cargo is lifted.\n",
        ),
    ] {
        let path = source.join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, text)?;
    }
    site_fixture::build_prepared(root, source).await
}

/// The labels of the untitled list, and whether each titled group is open,
/// on the page at `route`.
fn sidebar_state(
    built: &site_fixture::Built,
    route: &str,
) -> (Vec<String>, Vec<(String, bool)>) {
    let page = site_fixture::page(&built.site(), route);
    let untitled = site_fixture::texts(
        &page,
        ".sidebar-content > nav[aria-label=Documentation] li",
    );
    let groups = Selector::parse(".sidebar-content > .sidebar-group").unwrap();
    let heading = Selector::parse("summary").unwrap();
    let groups = page
        .select(&groups)
        .map(|group| {
            let label = group.select(&heading).next().unwrap();
            (
                label.text().collect::<String>().trim().to_owned(),
                group.value().attr("open").is_some(),
            )
        })
        .collect();
    (untitled, groups)
}

/// Pages outside every group are the top level of the sidebar, wherever they
/// are ordered, so each titled group starts collapsed beneath them. Only
/// without such pages is the first group the top level.
#[tokio::test]
async fn untitled_pages_are_the_top_level_of_the_sidebar() -> Result<()> {
    let states = |berths, cranes| {
        vec![("Berths".to_owned(), berths), ("Cranes".to_owned(), cranes)]
    };
    // The second home page is ordered after both groups.
    for home in ["", "---\nnav_order: 9\n---\n"] {
        let built = build_harbour(home).await?;
        let (untitled, groups) = sidebar_state(&built, "");
        assert_eq!(untitled, ["Harbour"], "{home}");
        assert_eq!(groups, states(false, false), "{home}");
        let (_, groups) = sidebar_state(&built, "docs/cranes/lift");
        assert_eq!(groups, states(false, true), "{home}");
    }

    let built = build_harbour("---\nnav_exclude: true\n---\n").await?;
    let (untitled, groups) = sidebar_state(&built, "");
    assert!(untitled.is_empty(), "{untitled:?}");
    assert_eq!(groups, states(true, false));
    let (_, groups) = sidebar_state(&built, "docs/cranes/lift");
    assert_eq!(groups, states(true, true));
    Ok(())
}
