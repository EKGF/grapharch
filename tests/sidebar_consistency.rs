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
