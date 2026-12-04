//! Data pages keep one stable route: an ontology or concept scheme page is
//! routed by its IRI, any other file page by its whole path, a file may
//! pin its route with a `ga:permalink`, and terms are anchored by their
//! local names.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    scraper::Selector,
    site_fixture::{build, page, sidebar, texts},
    std::path::Path,
};

fn exists(site: &Path, route: &str) -> bool {
    site.join(route).join("index.html").is_file()
}

fn ids(html: &scraper::Html) -> Vec<String> {
    html.select(&Selector::parse("main [id]").unwrap())
        .filter_map(|node| node.value().attr("id").map(str::to_owned))
        .collect()
}

#[tokio::test]
async fn data_routes_are_stable_and_collision_free() -> Result<()> {
    let built = build("stable-routes").await?;
    let site = built.site();
    // Files whose paths joined with hyphens, or without separators, used to
    // share a route.
    for (route, term) in [
        ("data/ontologies/a-b/c.ttl", "Alpha"),
        ("data/ontologies/a/b-c.ttl", "Beta"),
        ("data/ontologies/a/bc.ttl", "Gamma"),
        ("data/ontologies/ab/c.ttl", "Delta"),
    ] {
        let html = page(&site, route);
        assert!(
            texts(&html, "main").join(" ").contains(term),
            "{route}: {term} not documented"
        );
    }
    // Ontology and concept scheme pages are routed by their IRIs, whatever
    // kind of model the file is classified as.
    let harbour = page(&site, "data/ontologies/harbour");
    assert!(sidebar(&harbour).contains("Harbour ontology"));
    assert!(exists(&site, "data/ontologies/harbour-shapes"));
    assert!(!exists(&site, "data/shapes/harbour-shapes"));
    assert!(exists(&site, "data/taxonomies/vessels"));
    // The slug is readable: a declared ga:slug, else the preferred prefix,
    // else the meaningful words of the IRI path.
    assert!(exists(&site, "data/ontologies/freight"));
    assert!(exists(&site, "data/ontologies/ports"));
    assert!(exists(
        &site,
        "data/ontologies/fibo-fnd-relations"
    ));
    // A known vocabulary takes the prefix the shipped registry gives it.
    assert!(exists(&site, "data/ontologies/skos"));
    // A second ontology reading `harbour` takes a short hash.
    let others: Vec<String> = std::fs::read_dir(site.join("data/ontologies"))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("harbour-") && name != "harbour-shapes")
        .collect();
    assert_eq!(others.len(), 1, "{others:?}");
    assert_eq!(
        others[0].len(),
        "harbour-".len() + 6,
        "{others:?}"
    );
    // Terms are anchored by local name; the one outside the page's own
    // namespace that shares it is qualified.
    let anchors = ids(&harbour);
    assert!(
        anchors.iter().any(|id| id == "term:Berth"),
        "{anchors:?}"
    );
    assert!(
        anchors
            .iter()
            .any(|id| id.starts_with("term:Berth-") && id.len() == 27),
        "{anchors:?}"
    );
    // A file pins its route with a permalink.
    assert!(exists(&site, "pinned"));
    assert!(!exists(&site, "data/ontologies/vocab/pinned.ttl"));
    Ok(())
}
