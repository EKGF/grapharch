//! RDF files that declare an ontology, a SKOS concept scheme or SHACL shapes
//! are documented in the Data chapter's Ontologies, Taxonomies and Shapes
//! subsections, each under its own index page, not among the guides.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    site_fixture::{build, current_tab, overview, page, sidebar, table, texts},
};

#[tokio::test]
async fn ontologies_taxonomies_and_shapes_are_data_subsections() -> Result<()> {
    let built = build("models").await?;
    let site = built.site();
    let data = page(&site, "data");
    let rows: Vec<_> = overview(&data)
        .into_iter()
        .map(|(name, count, _)| format!("{name} {count}"))
        .collect();
    assert_eq!(rows, [
        "Datasets 3 (0 with their own page)",
        "Ontologies 1",
        "Taxonomies 1",
        "Shapes 1"
    ]);
    for (index, file, title, term) in [
        (
            "data/ontologies",
            "ontology/harbour.ttl",
            "Harbour ontology",
            "Berth",
        ),
        (
            "data/taxonomies",
            "taxonomy/vessels.ttl",
            "Vessel types",
            "Ferry",
        ),
        (
            "data/shapes",
            "shapes/berth.ttl",
            "Berth shapes",
            "Berth shape",
        ),
    ] {
        let html = page(&site, index);
        assert_eq!(current_tab(&html), ["Data"], "{index}");
        let rows = table(&html);
        assert_eq!(rows.len(), 1, "{index}: {rows:?}");
        assert_eq!(rows[0].0[0], file);
        assert_eq!(rows[0].0[1], title);
        let detail = page(
            &site,
            &format!("{index}/{}", rows[0].1.trim_end_matches('/')),
        );
        assert_eq!(current_tab(&detail), ["Data"], "{index}");
        assert!(
            texts(&detail, "main").join(" ").contains(term),
            "{index}: {term} not documented"
        );
        assert!(
            sidebar(&detail).contains(title),
            "{index}: sidebar"
        );
    }
    let guides = sidebar(&page(&site, ""));
    for model in ["Harbour ontology", "Vessel types", "Berth shapes"] {
        assert!(
            !guides.contains(model),
            "documentation sidebar lists {model}: {guides}"
        );
    }
    Ok(())
}
