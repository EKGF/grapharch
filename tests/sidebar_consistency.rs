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
