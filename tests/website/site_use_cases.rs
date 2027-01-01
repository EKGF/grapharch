//! Use case folders become one dataset, with every found file as a
//! distribution and the queries and documents embedded, and one page per
//! use case with everything it owns beneath it.
use {
    crate::{pdf_pages, site_fixture},
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::{build_policy::BuildPolicy, dataset::Dataset},
    pdf_pages::PdfPages,
    scraper::{Html, Selector},
    site_fixture::{
        build_in_place,
        build_prepared,
        page,
        prepare,
        table,
        tabs,
        texts,
    },
    std::collections::BTreeSet,
};

/// The `(text, href)` of every link `selector` matches.
fn links(html: &Html, selector: &str) -> Vec<(String, String)> {
    html.select(&Selector::parse(selector).unwrap())
        .map(|link| {
            (
                link.text().collect::<String>().trim().to_owned(),
                link.value().attr("href").unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

/// The rail as `label value` lines.
fn rail(html: &Html) -> Vec<String> { texts(html, ".page-rail li") }

#[tokio::test]
async fn use_case_folders_become_one_dataset_and_a_page_per_use_case()
-> Result<()> {
    let built = build_in_place("use-cases").await?;
    let site = built.site();
    let graph = std::fs::read_to_string(built.output.join("documentation.nq"))?;

    // One dataset, a distribution for each file found.
    assert_eq!(
        graph
            .lines()
            .filter(|line| {
                line.contains("rdf-syntax-ns#type> ") &&
                    line.contains("grapharch#UseCaseDataset>")
            })
            .filter_map(|line| line.split_whitespace().next())
            .collect::<BTreeSet<_>>()
            .len(),
        1
    );
    let dataset = page(&site, "data/datasets/use-cases");
    // The list of files is a page of the Use cases chapter.
    assert_eq!(
        texts(&dataset, ".repository-tabs a[aria-current]"),
        ["Use cases"]
    );
    let files: Vec<String> = table(&dataset)
        .into_iter()
        .map(|(row, _)| row[0].clone())
        .collect();
    for file in [
        "operations/berths/README.md",
        "operations/berths/use-case.ttl",
        "operations/berths/planning/stories/list-free-berths/default.rq",
        "operations/berths/planning/stories/list-free-berths/forgotten.rq",
        "operations/berths/planning/stories/list-free-berths/impl/sparql.ttl",
    ] {
        assert!(
            files.iter().any(|row| row == file),
            "{file}: {files:?}"
        );
    }
    assert!(!files.iter().any(|file| file == "reference/people.ttl"));
    let index = page(&site, "data/datasets");
    let listed: Vec<String> = table(&index)
        .into_iter()
        .map(|(row, _)| row[0].clone())
        .collect();
    assert!(
        !listed.iter().any(|file| file.starts_with("operations/")),
        "claimed files are not datasets of their own: {listed:?}"
    );
    // The Use cases chapter documents the files: Datasets has no entry for
    // them, and says where their list is.
    assert!(
        !texts(&index, "nav[aria-label=Datasets]")
            .join(" ")
            .contains("Use cases"),
        "the use case dataset is no entry of Datasets"
    );
    assert!(
        links(&index, "main a")
            .iter()
            .any(|(text, _)| text == "one dataset of their own"),
        "Datasets links the list of use case files"
    );
    // The texts of queries and documents are statements of that dataset.
    assert!(graph.contains("story-impl-sparql#sparql> \"SELECT ?berth"));
    assert!(graph.contains("grapharch#documentText> \"# Planning notes"));
    // An embedded document is not also an ordinary page.
    assert!(!site.join("operations").exists());

    let chapter = page(&site, "uc");
    assert!(tabs(&chapter).contains(&"Use cases".to_owned()));
    // A row for every use case, beneath the one it is part of.
    let rows: Vec<Vec<String>> =
        table(&chapter).into_iter().map(|(row, _)| row).collect();
    assert_eq!(
        links(&chapter, ".ga-outline tbody td:first-child a").len(),
        7,
        "{rows:?}"
    );
    assert_eq!(rows[0], [
        "Level 1 Operations",
        "Area",
        "Everything that happens at the quay.",
        ""
    ]);
    assert_eq!(rows[1], [
        "Level 2 Berth management",
        "Area",
        "Knows which vessel lies where.",
        "1"
    ]);
    assert!(
        rows.iter().any(|row| row[2] == "Not described yet."),
        "{rows:?}"
    );

    let berths = page(&site, "uc/area/berths");
    assert_eq!(texts(&berths, "h1"), ["Berth management"]);
    assert_eq!(texts(&berths, "h1 + .title-badge"), ["Area"]);
    assert_eq!(rail(&berths), [
        "Overview",
        "Lifecycle Pilot",
        "Outcomes 1",
        "Personas 0",
        "Stories 1",
        "Scenarios 0",
        "Data Elements 0",
        "Workflows 0",
        "Datasets 0",
        "Ownership 2",
        "Profiles 0",
        "Dependencies 5",
        "Quality 21%",
    ]);
    assert_eq!(
        texts(&berths, ".page-rail a[aria-current=page]"),
        ["Overview"]
    );
    // Beside each other, the content's first line and the first part share a
    // baseline.
    let style = std::fs::read_to_string(site.join("style.css"))?;
    assert!(style.contains(
        ".railed-frame{grid-template-columns:13.5rem \
         minmax(0,1fr);gap:2.75rem;align-items:baseline}"
    ));
    // The page has no outline, so its content takes that column too.
    assert!(texts(&berths, ".page-outline").is_empty());
    assert!(style.contains(
        ".site-layout:has(>.site-navigation):not(:has(>.page-outline)):\
         has(>main>article>.railed)>main{grid-column:2/-1}"
    ));
    // A part with nothing in it is stated, and leads nowhere.
    assert_eq!(texts(&berths, ".page-rail li > span").len(), 4);
    assert!(!site.join("uc/area/berths/-/workflows").exists());
    // The indentation of the literal is not a code block.
    assert!(texts(&berths, "main pre").is_empty());
    assert!(
        texts(&berths, "main p")
            .contains(&"A second paragraph, indented like the first.".into())
    );
    // Its Markdown file is part of the page, links included.
    assert!(links(&berths, "main article p a").contains(&(
        "the planning notes".to_owned(),
        "../../../uc/service/planning/".to_owned()
    )));
    let lifecycle = page(&site, "uc/area/berths/-/lifecycle");
    assert_eq!(texts(&lifecycle, "main ol li"), [
        "Design",
        "Pilot (current state)"
    ]);

    let route = "story/planning/list-free-berths";
    let query = page(&site, &format!("{route}/-/query"));
    assert!(
        texts(&query, "main pre")[0]
            .starts_with("SELECT ?berth WHERE { ?berth a")
    );
    assert_eq!(texts(&query, ".page-rail a[aria-current]"), [
        "Query 1"
    ]);
    let scenarios = page(&site, &format!("{route}/-/scenarios"));
    let content = texts(&scenarios, "main article").join(" ");
    for stated in ["Vessel name is", "Aurora", "North 3"] {
        assert!(content.contains(stated), "{stated}: {content}");
    }
    let story = page(&site, route);
    assert_eq!(texts(&story, "h1"), ["List the free berths"]);
    assert_eq!(texts(&story, "h1 + .title-badge"), ["Story"]);
    assert_eq!(rail(&story), [
        "Overview",
        "Lifecycle Pilot",
        "Personas 1",
        "Outcomes 1",
        "Inputs 1",
        "Outputs 1",
        "Scenarios 1",
        "Query 1",
        "Dependencies 1",
        "Files 2",
        "Quality 4/4",
    ]);
    // The trail names the use case once.
    let trail = texts(&story, ".breadcrumbs a, .breadcrumbs > span");
    assert_eq!(
        trail.iter().filter(|t| t.contains("planning")).count(),
        1
    );
    assert_eq!(trail.last().unwrap(), "List the free berths");
    // The sidebar shows use cases only, and marks the one the page is in.
    assert_eq!(
        texts(&story, ".repository-sidebar a[aria-current]"),
        ["Berth planning Service · 1"]
    );
    Ok(())
}

#[tokio::test]
async fn without_stories_the_table_does_not_mention_them() -> Result<()> {
    let (root, source) = prepare("use-cases")?;
    std::fs::remove_dir_all(source.join("operations/berths/planning/stories"))?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    let chapter = page(&site, "uc");
    assert_eq!(texts(&chapter, ".ga-outline th"), [
        "Use case",
        "Stereotype",
        "Description"
    ]);
    assert_eq!(
        texts(&chapter, ".ga-outline tr:nth-child(2) td"),
        [
            "Level 2 Berth management",
            "Area",
            "Knows which vessel lies where."
        ]
    );
    assert!(texts(&chapter, "main p").contains(
        &"7 use cases, each use case beneath the one it is part of.".into()
    ));
    // The table takes the column an outline of headings would have.
    let style = std::fs::read_to_string(site.join("style.css"))?;
    assert!(texts(&chapter, ".page-outline").is_empty());
    assert!(style.contains(
        ".site-layout:has(>.site-navigation):not(:has(>.page-outline)):\
         has(>main>article>.ga-outline)>main{grid-column:2/-1}"
    ));
    Ok(())
}

#[tokio::test]
async fn the_overview_shows_the_tree_around_the_use_case() -> Result<()> {
    let built = build_in_place("use-cases").await?;
    let site = built.site();
    let planning = page(&site, "uc/service/planning");
    assert_eq!(
        links(&planning, ".ga-tree a"),
        [
            ("Operations", "../../../uc/area/operations/"),
            ("Berth management", "../../../uc/area/berths/"),
            ("Tide tables", "../../../uc/service/tides/"),
            ("Moon phases", "../../../uc/service/moon/"),
            (
                "Berth repair",
                "../../../uc/service/planning-5c7cbdb5/"
            ),
        ]
        .map(|(label, href)| (label.to_owned(), href.to_owned()))
    );
    assert_eq!(
        texts(&planning, ".ga-tree [aria-current=page]"),
        ["Berth planning"]
    );
    assert_eq!(
        planning
            .select(&Selector::parse(".ga-tree").unwrap())
            .next()
            .and_then(|tree| tree.value().attr("aria-label")),
        Some("Berth planning in the tree of use cases")
    );
    // A root has no parent row; a leaf still shows what is above it.
    let root = page(&site, "uc/area/operations");
    assert_eq!(
        texts(&root, ".ga-tree > ul > li > [aria-current=page]"),
        ["Operations"]
    );
    assert!(
        texts(&root, "main p")
            .iter()
            .any(|text| text.starts_with("A use case at the top of the tree"))
    );
    let leaf = page(&site, "uc/service/moon");
    assert_eq!(links(&leaf, ".ga-tree a").len(), 4);
    // A parent nobody defines is reported; the known one is used.
    let repair = page(&site, "uc/service/planning-5c7cbdb5");
    assert_eq!(texts(&repair, ".ga-relations a"), [
        "Berth management"
    ]);
    assert_eq!(texts(&repair, ".ga-relations .title-badge"), [
        "Area"
    ]);
    let issues = std::fs::read_to_string(site.join("quality-issues.html"))?;
    for code in [
        "use-case-unknown-parent",
        "use-case-slug-collision",
        "use-case-query-unbound",
        "use-case-query-missing",
        "use-case-without-stereotype",
    ] {
        assert!(issues.contains(code), "{code}");
    }
    Ok(())
}

/// A configured website of the use cases, whose profile states `profile`.
async fn configured(
    profile: &str,
) -> Result<(tempfile::TempDir, website::CollectedWebsite)> {
    let (root, source) = prepare("use-cases")?;
    let definitions = source.join("site.ttl");
    std::fs::write(
        &definitions,
        format!(
            "@prefix dct: <http://purl.org/dc/terms/> .\n@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n<urn:p> a \
             ga:Project ; dct:title \"Harbour\" ; ga:scope <urn:s> ; \
             ga:target <urn:t> .\n<urn:t> a ga:Target ; ga:renderer ga:WebsiteRenderer ; \
             ga:destination \"site\" ; ga:scope <urn:s> ; ga:profile <urn:f> \
             .\n<urn:s> a ga:Scope .\n<urn:f> a ga:Profile {profile}.\n"
        ),
    )?;
    let built =
        website::collect(&source, &definitions, "urn:p", "urn:t", 2).await?;
    Ok((root, built))
}

#[tokio::test]
async fn a_configured_website_has_the_pages_from_its_graph_alone() -> Result<()>
{
    let (root, built) = configured("").await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    drop(root);
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .with_policy(BuildPolicy::Lenient)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("website failed")
    };
    let story = page(
        &site.directory,
        "story/planning/list-free-berths/-/query",
    );
    assert_eq!(rail(&story).len(), 11);
    assert!(texts(&story, "main pre")[0].contains("ontology#Berth"));
    let planning = page(&site.directory, "uc/service/planning");
    assert_eq!(links(&planning, ".ga-tree a").len(), 5);
    assert!(
        texts(&planning, "main p").contains(&"Plan a week ahead.".to_owned())
    );
    Ok(())
}

#[tokio::test]
async fn a_profile_can_omit_the_use_cases_chapter() -> Result<()> {
    let (_root, built) =
        configured("; ga:omitChapter ga:UseCasesChapter ").await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(site) = Publisher::new(built.dataset.clone())
        .with_policy(BuildPolicy::Lenient)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("website failed")
    };
    for chapter in ["uc", "story", "persona", "outcome"] {
        assert!(
            !site.directory.join(chapter).exists(),
            "{chapter}"
        );
    }
    // Data elements are data, whether or not use cases are shown.
    let element = page(&site.directory, "data-element/berth-name");
    assert_eq!(rail(&element), [
        "Overview",
        "Data Element Sets 0",
        "Manifestations 0",
        "Sightings 0",
    ]);
    Ok(())
}

#[tokio::test]
async fn the_pdf_has_a_summary_of_the_use_cases_and_no_page_of_theirs()
-> Result<()> {
    let built = build_in_place("use-cases").await?;
    let bytes = std::fs::read(built.site().join("harbour-ontology.pdf"))?;
    let pdf = PdfPages::read(bytes)?;
    let mut text = String::new();
    for index in 0..pdf.len() {
        for line in pdf.text(index)?.lines {
            text.push_str(&line.text);
            text.push('\n');
        }
    }
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for stated in [
        "Operations · Area",
        "Everything that happens at the quay.",
        "Berth management · Area · 1 story",
        "Knows which vessel lies where.",
        "Moon phases",
        "Not described yet.",
    ] {
        assert!(words.contains(stated), "{stated}: {words}");
    }
    for detail in [
        // The parts of a use case, its queries, and the list of its files.
        "Ownership · Operations",
        "Quality · Berth planning",
        "List the free berths",
        "SELECT ?berth",
        "impl/sparql.ttl",
        "A second paragraph, indented like the first.",
    ] {
        assert!(!words.contains(detail), "{detail}: {words}");
    }
    // The other chapters stay, and so do the website's own pages.
    assert!(words.contains("Harbour ontology"));
    assert!(built.site().join("uc/area/berths/index.html").exists());
    Ok(())
}
