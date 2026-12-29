//! Every data, schema and RDF file has exactly one home page, in one chapter
//! and section, wherever it sits in the repository: the sidebars list it
//! once, and every other listing links to that page.
use {
    crate::site_fixture,
    anyhow::Result,
    scraper::{Html, Selector},
    site_fixture::{build, page, sidebar, table, texts},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::Path,
    },
};

const FILES: [&str; 5] = [
    "src/api/profile.ttl",
    "src/rules/tariffs.ttl",
    "src/vocab/terms.ttl",
    "docs/tables/codes.csv",
    "src/schemas/berth.schema.json",
];

/// Every generated page route, relative to the site root.
fn routes(site: &Path, at: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            routes(site, &path, found);
        } else if path.file_name().is_some_and(|name| name == "index.html") {
            let route = path.parent().unwrap().strip_prefix(site).unwrap();
            found.push(route.to_string_lossy().into_owned());
        }
    }
}

/// `href` on the page at `route`, resolved to a site route.
fn resolve(route: &str, href: &str) -> String {
    let mut parts: Vec<&str> =
        route.split('/').filter(|part| !part.is_empty()).collect();
    for part in href.split('#').next().unwrap().split('/') {
        match part {
            "" | "." => {},
            ".." => {
                parts.pop();
            },
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// The sidebar links of every page, by tooltip: the routes they open.
fn sidebar_entries(site: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let mut all = Vec::new();
    routes(site, site, &mut all);
    let links =
        Selector::parse(".repository-sidebar-content a[title]").unwrap();
    let mut entries: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for route in all {
        let html = page(site, &route);
        for link in html.select(&links) {
            let (Some(title), Some(href)) = (
                link.value().attr("title"),
                link.value().attr("href"),
            ) else {
                continue
            };
            entries
                .entry(title.to_owned())
                .or_default()
                .insert(resolve(&route, href));
        }
    }
    entries
}

#[tokio::test]
async fn each_file_has_one_home_in_one_section() -> Result<()> {
    let built = build("file-homes").await?;
    let site = built.site();
    let entries = sidebar_entries(&site);
    let homes: BTreeMap<&str, &str> = [
        (
            "src/api/profile.ttl",
            "data/ontologies/src/api/profile.ttl",
        ),
        (
            "src/rules/tariffs.ttl",
            "data/datasets/src/rules/tariffs.ttl",
        ),
        (
            "src/vocab/terms.ttl",
            "data/ontologies/src/vocab/terms.ttl",
        ),
        (
            "docs/tables/codes.csv",
            "data/datasets/docs/tables/codes.csv",
        ),
        (
            "src/schemas/berth.schema.json",
            "data/schemas/src/schemas/berth.schema.json",
        ),
    ]
    .into();
    for file in FILES {
        let routes = entries.get(file).cloned().unwrap_or_default();
        assert_eq!(
            routes.into_iter().collect::<Vec<_>>(),
            [homes[file]],
            "{file} must have exactly one sidebar entry: {entries:?}"
        );
    }
    let mut all = Vec::new();
    routes(&site, &site, &mut all);
    assert!(
        !all.iter().any(|route| route.starts_with("reference")),
        "no RDF file keeps a Documentation reference page: {all:?}"
    );
    // The Documentation sidebar holds only authored pages.
    let guides = sidebar(&page(&site, ""));
    for name in ["profile", "tariffs", "terms", "Bollard", "Day rate", "SRC"] {
        assert!(!guides.contains(name), "{name} in {guides}");
    }
    // The Data landing page counts every listed file.
    let landing = site_fixture::overview(&page(&site, "data"));
    assert_eq!(landing[0].0, "Datasets");
    assert_eq!(landing[0].1, "4 (2 with their own page)");
    // Datasets lists every distribution, linking each to its home page.
    let datasets = page(&site, "data/datasets");
    let rows: BTreeMap<String, String> = table(&datasets)
        .into_iter()
        .map(|(cells, href)| {
            (cells[0].clone(), resolve("data/datasets", &href))
        })
        .collect();
    for file in &FILES[..4] {
        assert_eq!(
            rows.get(*file).map(String::as_str),
            Some(homes[file])
        );
    }
    // A distribution homed elsewhere shows its metadata on that page.
    let profile = page(&site, homes["src/api/profile.ttl"]);
    let text = texts(&profile, "main").join(" ");
    assert!(
        text.contains("Distribution") && text.contains("Turtle"),
        "{text}"
    );
    // Code pages do not list data files.
    for route in all.iter().filter(|route| route.starts_with("code")) {
        let text = texts(&page(&site, route), "main").join(" ");
        for file in FILES {
            let name = file.rsplit('/').next().unwrap();
            assert!(!text.contains(name), "{route} lists {file}");
        }
    }
    Ok(())
}

fn outline(html: &Html) -> Vec<String> { texts(html, ".page-outline a") }

#[tokio::test]
async fn reference_subjects_render_once_and_instances_have_pages() -> Result<()>
{
    let built = build("file-homes").await?;
    let site = built.site();
    let tariffs = page(&site, "data/datasets/src/rules/tariffs.ttl");
    assert_eq!(texts(&tariffs, "main h1"), ["tariffs.ttl"]);
    assert_eq!(outline(&tariffs)[..2], [
        "3 instances",
        "Distribution"
    ]);
    let main = texts(&tariffs, "main").join(" ");
    // The page lists its instances; each has a page of its own.
    assert_eq!(main.matches("Day rate").count(), 1, "{main}");
    let unlabelled = "urn:uuid:5d1e8b30-0002-4f2a-8c11-9a8b7c6d5e02";
    assert_eq!(main.matches(unlabelled).count(), 1, "{main}");
    let rate = page(&site, "tariff/day-rate");
    assert_eq!(texts(&rate, "main h1"), ["Day rate"]);
    let iri = "urn:uuid:5d1e8b30-0001-4f2a-8c11-9a8b7c6d5e01";
    assert_eq!(
        texts(&rate, "main").join(" ").matches(iri).count(),
        1,
        "one chip"
    );
    // A class-only vocabulary is an ontology, titled after its file.
    let profile = page(&site, "data/ontologies/src/api/profile.ttl");
    assert_eq!(texts(&profile, "main h1"), ["profile.ttl"]);
    assert_eq!(outline(&profile)[..4], [
        "Bollard",
        "Mooring",
        "5 instances",
        "Distribution"
    ]);
    let ontologies = sidebar(&profile);
    assert!(
        ontologies.contains("profile.ttl") && ontologies.contains("terms.ttl")
    );
    Ok(())
}
