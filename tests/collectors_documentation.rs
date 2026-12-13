#[path = "support/frontmatter.rs"]
mod frontmatter;

use {
    anyhow::Result,
    pulldown_cmark::{Event, Parser, Tag},
    serde::Deserialize,
    std::{collections::HashSet, path::Path},
};

const PAGES: &[&str] = &[
    "README.md",
    "rdf-files.md",
    "rdf-urls.md",
    "markdown-files.md",
    "sparql-files.md",
    "sparql-endpoints.md",
    "published-specifications.md",
    "legal-preambles.md",
    "images.md",
    "code-examples.md",
    "text-downloads.md",
    "repository-publications.md",
    "plantuml.md",
    "fletcher.md",
    "abbreviation-files.md",
    "people.md",
    "adr.md",
];

#[derive(Deserialize)]
struct Metadata {
    title:     String,
    parent:    Option<String>,
    permalink: String,
}

#[tokio::test]
async fn collectors_catalogue_has_unique_navigation_practical_examples_and_resolved_links()
-> Result<()> {
    let mut titles = HashSet::new();
    let mut routes = HashSet::new();
    for (index, name) in PAGES.iter().enumerate() {
        let path = Path::new("docs/collectors").join(name);
        let source = tokio::fs::read_to_string(&path).await?;
        let (frontmatter, body) = frontmatter::parse(&source)?;
        let metadata: Metadata = serde_yaml::from_str(frontmatter)?;
        assert!(
            titles.insert(metadata.title.clone()),
            "duplicate navigation title"
        );
        assert!(
            routes.insert(metadata.permalink.clone()),
            "duplicate permalink"
        );
        if index == 0 {
            assert_eq!(metadata.title, "Collectors");
            assert!(metadata.parent.is_none());
            assert_eq!(metadata.permalink, "/collectors/");
        } else {
            assert!(
                !metadata.title.ends_with(" Collector"),
                "redundant collector sidebar label: {}",
                metadata.title
            );
            assert_eq!(metadata.parent.as_deref(), Some("Collectors"));
            assert!(
                body.contains("```"),
                "{name} needs a practical example"
            );
            assert!(
                body.contains("documentable-things/") ||
                    body.contains("usage/skos-taxonomies") ||
                    body.contains("usage/use-case-trees"),
                "{name} needs an explicit documentable-thing mapping"
            );
        }
        for event in Parser::new(body) {
            if let Event::Start(Tag::Link { dest_url, .. }) = event {
                let destination = dest_url.split('#').next().unwrap();
                if destination.is_empty() ||
                    url::Url::parse(destination).is_ok()
                {
                    continue;
                }
                assert!(
                    async_fs_io::try_exists(
                        path.parent().unwrap().join(destination)
                    )
                    .await?,
                    "{name}: broken local link {destination}"
                );
            }
        }
    }
    let sources =
        tokio::fs::read_to_string("docs/features/sources/README.md").await?;
    assert!(sources.contains("../../collectors/README.md"));
    Ok(())
}

#[tokio::test]
async fn collectors_are_a_top_level_generated_navigation_group() -> Result<()> {
    use {
        grapharch::publication::{
            app::website,
            renderers::registry::{PublishOutcome, Publisher},
        },
        scraper::{Html, Selector},
    };
    let source = tempfile::tempdir()?;
    async_fs_io::write_bytes(source.path().join("grapharch.ttl"), (r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix dct:<http://purl.org/dc/terms/> .
<urn:collectors:project> a ga:Project; dct:title "Grapharch";ga:scope <urn:collectors:scope>;ga:target <urn:collectors:website> .
<urn:collectors:scope> a ga:Scope . <urn:collectors:profile> a ga:Profile .
<urn:collectors:website> a ga:Target;dct:title "Collectors";ga:scope <urn:collectors:scope>;ga:profile <urn:collectors:profile>;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "site" .
"#).as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("---\ntitle: Home\npermalink: /\nnav_exclude: true\n---\n# Home\n")
            .as_ref(),
    )
    .await?;
    // Stream the actual directory so a new sidebar page cannot escape the
    // catalogue comparison by being omitted from the fixture's page list.
    let mut pages = tokio::fs::read_dir("docs/collectors").await?;
    while let Some(page) = pages.next_entry().await? {
        if page
            .path()
            .extension()
            .is_none_or(|extension| extension != "md")
        {
            continue;
        }
        let original = tokio::fs::read_to_string(page.path()).await?;
        let (frontmatter, _) = frontmatter::parse(&original)?;
        let metadata: Metadata = serde_yaml::from_str(frontmatter)?;
        let path = source.path().join("collectors").join(page.file_name());
        async_fs_io::ensure_dir(path.parent().unwrap()).await?;
        async_fs_io::write_bytes(
            path,
            (format!("---\n{frontmatter}\n---\n# {}\n", metadata.title))
                .as_ref(),
        )
        .await?;
    }
    async_fs_io::write_bytes(
        source.path().join("usage.md"),
        ("---\ntitle: Usage\npermalink: /usage/\n---\n# Usage\n").as_ref(),
    )
    .await?;
    let built = website::collect(
        source.path(),
        &source.path().join("grapharch.ttl"),
        "urn:collectors:project",
        "urn:collectors:website",
        2,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(built.dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    let document = Html::parse_document(&html);
    let catalogue = sidebar_group(&document, "Collectors")
        .expect("Collectors needs a top-level navigation group");
    let links = Selector::parse("li a").unwrap();
    let actual: Vec<_> = catalogue
        .select(&links)
        .map(|link| link.text().collect::<String>())
        .filter(|title| title != "Collectors")
        .collect();
    let index = tokio::fs::read_to_string("docs/collectors/README.md").await?;
    let expected: Vec<_> = index
        .lines()
        .filter_map(|line| line.strip_prefix("| ["))
        .map(|line| {
            line.split_once("](")
                .unwrap()
                .0
                .trim_end_matches(" Collector")
                .to_owned()
        })
        .collect();
    assert_eq!(
        actual, expected,
        "each collector in the catalogue needs its own matching sidebar entry"
    );
    let usage = sidebar_group(&document, "Usage")
        .expect("repository discovery belongs in Usage");
    assert!(usage.select(&links).any(|link| {
        link.text().collect::<String>() == "Repository Scanners"
    }));
    Ok(())
}

/// The navigation a titled sidebar group heads: the list following the
/// `.sidebar-heading` heading whose text is `title`.
fn sidebar_group<'a>(
    document: &'a scraper::Html,
    title: &str,
) -> Option<scraper::ElementRef<'a>> {
    document
        .select(
            &scraper::Selector::parse(".site-navigation .sidebar-heading")
                .unwrap(),
        )
        .find(|heading| heading.text().collect::<String>().trim() == title)
        .and_then(|heading| {
            heading.next_siblings().find_map(scraper::ElementRef::wrap)
        })
}
