//! What the tables of a generated page say.
use {
    super::site_fixture::{Built, build_prepared, copy, prepare, texts},
    anyhow::Result,
    scraper::{ElementRef, Html, Selector},
    std::path::Path,
};

/// The harbour with the files of `use-case-sections`.
#[allow(dead_code, reason = "not every test that uses these words")]
pub async fn pilotage() -> Result<Built> {
    let (root, source) = prepare("use-cases")?;
    let more = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/chapters/use-case-sections");
    for folder in ["operations", "reference"] {
        copy(&more.join(folder), &source.join(folder));
    }
    build_prepared(root, source).await
}

pub fn words(node: ElementRef<'_>) -> String {
    node.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn all(html: &Html, selector: &str) -> Vec<String> {
    html.select(&Selector::parse(selector).unwrap())
        .map(words)
        .collect()
}

/// The cells of the row that starts with `name`, by the heading of each.
pub fn row(html: &Html, name: &str) -> Vec<(String, String)> {
    let cells = Selector::parse("td").unwrap();
    for table in html.select(&Selector::parse("main table").unwrap()) {
        let heads = table
            .select(&Selector::parse("th").unwrap())
            .map(words)
            .collect::<Vec<_>>();
        for row in table.select(&Selector::parse("tbody tr").unwrap()) {
            let row: Vec<String> = row.select(&cells).map(words).collect();
            if row.first().is_some_and(|first| first.starts_with(name)) {
                return heads.into_iter().zip(row).collect();
            }
        }
    }
    panic!("no row {name}: {:?}", texts(html, "main table"));
}

/// The cell of the row `name` beneath `head`.
pub fn cell(html: &Html, name: &str, head: &str) -> String {
    row(html, name)
        .into_iter()
        .find(|(of, _)| of == head)
        .unwrap_or_else(|| panic!("no column {head}"))
        .1
}

pub fn rail(html: &Html, part: &str) -> String {
    all(html, ".page-rail li")
        .into_iter()
        .find_map(|entry| Some(entry.strip_prefix(part)?.trim().to_owned()))
        .unwrap()
}

/// The things of the row `name` of an overview.
#[allow(dead_code, reason = "not every test that uses these words")]
pub fn relation(html: &Html, name: &str) -> Vec<String> {
    let strong = Selector::parse("strong").unwrap();
    let things = Selector::parse("ul > li").unwrap();
    html.select(&Selector::parse(".ga-relations > ul > li").unwrap())
        .find(|row| {
            row.select(&strong)
                .next()
                .is_some_and(|found| words(found) == name)
        })
        .map(|row| row.select(&things).map(words).collect())
        .unwrap_or_default()
}
