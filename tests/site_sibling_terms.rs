//! A term IRI documented by a registered sibling website links to that
//! website's term page and anchor; any other HTTP(S) term IRI links to
//! itself, never bare code.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    scraper::Selector,
    site_fixture::{build, page},
};

#[tokio::test]
async fn sibling_terms_link_to_their_sites_and_other_terms_to_their_iris()
-> Result<()> {
    let built = build("sibling-terms").await?;
    let html = page(&built.site(), "data/ontologies/be-entities");
    // Other websites reach the page by the ontology's IRI alone.
    let resolver = std::fs::read_to_string(
        built
            .site()
            .join("iri/spec.example.org_be_Entities/index.html"),
    )?;
    assert!(
        resolver.contains("../../data/ontologies/be-entities/"),
        "{resolver}"
    );
    let hrefs: Vec<String> = html
        .select(&Selector::parse("main a[href]").unwrap())
        .filter_map(|link| link.value().attr("href").map(str::to_owned))
        .collect();
    assert!(
        hrefs.iter().any(|href| {
            href ==
            "https://example.github.io/fnd/iri/\
             spec.example.org_fnd_Relations_Relations/#term:hasName"
        }),
        "{hrefs:?}"
    );
    assert!(
        hrefs
            .iter()
            .any(|href| href == "https://other.example.net/party/Party"),
        "{hrefs:?}"
    );
    assert!(
        !hrefs.iter().any(|href| href.contains("urn:example:local")),
        "{hrefs:?}"
    );
    Ok(())
}
