//! Slugs that collide again after their first qualification, as when two
//! files declare the same concept scheme IRI, are qualified further instead
//! of failing the build.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {anyhow::Result, site_fixture::build};

#[tokio::test]
async fn repeated_slug_collisions_are_qualified_further() -> Result<()> {
    let built = build("slug-collisions").await?;
    let site = built.site();
    let mut pages = Vec::new();
    for index in ["data/ontologies", "data/taxonomies"] {
        for entry in std::fs::read_dir(site.join(index))? {
            let entry = entry?;
            if entry.path().join("index.html").is_file() {
                pages.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    pages.sort();
    // Five pages read `scheme`: one keeps it, each other takes a distinct
    // six-hex qualification.
    let schemes: Vec<_> = pages
        .iter()
        .filter(|page| page.starts_with("scheme"))
        .collect();
    assert_eq!(schemes.len(), 5, "{pages:?}");
    assert!(schemes.iter().any(|page| page.as_str() == "scheme"));
    let mut lowered: Vec<_> =
        schemes.iter().map(|page| page.to_lowercase()).collect();
    lowered.dedup();
    assert_eq!(lowered.len(), 5, "{pages:?}");
    let issues = std::fs::read_to_string(site.join("quality-issues.html"))?;
    assert!(
        issues.contains("qualified-ontology-slug"),
        "{issues}"
    );
    Ok(())
}
