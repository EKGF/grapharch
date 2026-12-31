//! Data files become DCAT distributions of one repository catalogue, each
//! with media type, size, Git date, download link and a bounded schema
//! preview; code, documentation and configuration files do not.
use {
    crate::site_fixture,
    anyhow::{Result, ensure},
    site_fixture::{
        build_prepared,
        current_tab,
        overview,
        page,
        prepare,
        table,
        texts,
    },
    std::{collections::BTreeSet, path::Path, process::Command},
};

const DCAT_DISTRIBUTION: &str = "<http://www.w3.org/ns/dcat#Distribution>";

fn git(source: &Path, args: &[&str]) -> Result<()> {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=Example",
            "-c",
            "user.email=example@example.test",
        ])
        .args(args)
        .current_dir(source)
        .status()?;
    ensure!(status.success(), "git {args:?} failed");
    Ok(())
}

#[tokio::test]
async fn csv_parquet_and_turtle_are_the_only_distributions() -> Result<()> {
    let (root, source) = prepare("datasets")?;
    git(&source, &["init", "--quiet"])?;
    git(&source, &["add", "."])?;
    git(&source, &[
        "commit",
        "--quiet",
        "-m",
        "Add harbour data",
        "--date",
        "2026-05-04T10:00:00Z",
    ])?;
    let built = build_prepared(root, source).await?;
    let site = built.site();

    let graph = std::fs::read_to_string(built.output.join("documentation.nq"))?;
    let distributions: BTreeSet<_> = graph
        .lines()
        .filter(|line| {
            line.contains("rdf-syntax-ns#type> ") &&
                line.contains(DCAT_DISTRIBUTION)
        })
        .map(|line| line.split_whitespace().next().unwrap().to_owned())
        .collect();
    assert_eq!(distributions.len(), 3, "{distributions:?}");
    assert!(graph.contains("<http://www.w3.org/ns/dcat#Catalog>"));

    let data = page(&site, "data");
    let rows = overview(&data);
    assert_eq!(rows[0].0, "Datasets", "{rows:?}");
    // The Turtle file is homed in Ontologies; Datasets links it.
    assert_eq!(rows[0].1, "3 (2 with their own page)");

    let index = page(&site, "data/datasets");
    assert_eq!(current_tab(&index), ["Data"]);
    // Unique file names label their pages; the full path is the tooltip.
    let navigation = texts(&index, "nav[aria-label=Datasets]").join(" ");
    // The ontology file is homed in Ontologies, not listed again here.
    assert!(
        navigation.contains("berths.csv") &&
            !navigation.contains("harbour.ttl"),
        "{navigation}"
    );
    let hints: Vec<_> = index
        .select(
            &scraper::Selector::parse(".repository-sidebar a[title]").unwrap(),
        )
        .filter_map(|link| link.value().attr("title"))
        .collect();
    assert!(hints.contains(&"data/berths.csv"), "{hints:?}");
    let files: Vec<_> = table(&index)
        .into_iter()
        .map(|(cells, _)| cells[0].clone())
        .collect();
    assert_eq!(files, [
        "data/berths.csv",
        "data/berths.parquet",
        "ontology/harbour.ttl"
    ]);
    for (cells, _) in table(&index) {
        assert_eq!(
            cells[3], "2026-05-04",
            "Git date missing: {cells:?}"
        );
    }

    let csv = page(&site, "data/datasets/data/berths.csv");
    let fields: Vec<_> = table(&csv)
        .into_iter()
        .map(|(cells, _)| cells[1].clone())
        .collect();
    assert_eq!(fields, ["berth_no", "vessel", "arrived, hours"]);
    let facts = texts(&csv, "main li").join("\n");
    assert!(facts.contains("text/csv"), "{facts}");
    let download = csv
        .select(&scraper::Selector::parse("main a").unwrap())
        .filter_map(|link| link.value().attr("href"))
        .find(|href| href.contains("/blob/"))
        .expect("download link");
    assert!(
        download.starts_with("https://github.com/example/harbour/blob/") &&
            download.ends_with("/data/berths.csv"),
        "{download}"
    );

    let parquet = page(&site, "data/datasets/data/berths.parquet");
    let columns: Vec<_> = table(&parquet)
        .into_iter()
        .map(|(cells, _)| format!("{} {}", cells[1], cells[2]))
        .collect();
    assert_eq!(columns, [
        "berth_no INT32",
        "vessel BYTE_ARRAY",
        "arrived DOUBLE"
    ]);
    assert!(texts(&parquet, "main li").join(" ").contains("Rows 3"));

    // Its distribution metadata is a section of its Ontologies page.
    let turtle = page(&site, "data/ontologies/ontology/harbour.ttl");
    let body = texts(&turtle, "main").join(" ");
    assert!(body.contains("6 statements"), "{body}");
    let classes: Vec<_> = table(&turtle)
        .into_iter()
        .map(|(cells, _)| cells.join(" "))
        .collect();
    assert!(
        classes.iter().any(|row| row == "owl:Class 2"),
        "{classes:?}"
    );
    Ok(())
}

#[tokio::test]
async fn data_files_are_grouped_by_what_they_are() -> Result<()> {
    let (root, source) = prepare("datasets")?;
    for (path, content) in [
        (
            "infra/stack.json",
            r#"{"AWSTemplateFormatVersion":"2010-09-09","Resources":{}}"#,
        ),
        (
            "apis/viewer/cloudformation/params/dev.json",
            r#"[{"ParameterKey":"Stage","ParameterValue":"dev"}]"#,
        ),
        (
            "apis/viewer/cloudformation/tags/dev.json",
            r#"{"Team":"harbour"}"#,
        ),
        ("releases.json", r#"{"releases":[]}"#),
    ] {
        let file = source.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder"))?;
        std::fs::write(file, content)?;
    }
    let built = build_prepared(root, source).await?;
    let site = built.site();

    // A page for each kind is not an entry: seven files, six with a page
    // in Datasets.
    let rows = overview(&page(&site, "data"));
    assert_eq!(rows[0].0, "Datasets", "{rows:?}");
    assert_eq!(rows[0].1, "7 (6 with their own page)");

    let index = page(&site, "data/datasets");
    let navigation = texts(&index, "nav[aria-label=Datasets]").join(" ");
    for group in ["CloudFormation", "JSON documents", "Tables"] {
        assert!(
            navigation.contains(group),
            "{group}: {navigation}"
        );
    }
    assert!(
        !navigation.contains("RDF data"),
        "no RDF file has its page in Datasets: {navigation}"
    );
    assert_eq!(texts(&index, "main h2"), [
        "CloudFormation",
        "JSON documents",
        "Tables",
        "In other sections"
    ]);

    let stacks = page(&site, "data/dataset-kinds/cloudformation");
    assert_eq!(current_tab(&stacks), ["Data"]);
    let files: Vec<_> = table(&stacks)
        .into_iter()
        .map(|(cells, _)| cells[0].clone())
        .collect();
    assert_eq!(files, [
        "apis/viewer/cloudformation/params/dev.json",
        "apis/viewer/cloudformation/tags/dev.json",
        "infra/stack.json"
    ]);
    // Each file's page is beneath the page of its kind.
    let beneath: Vec<_> = stacks
        .select(
            &scraper::Selector::parse(".repository-sidebar a[title]").unwrap(),
        )
        .filter_map(|link| link.value().attr("title"))
        .collect();
    assert!(
        beneath.contains(&"infra/stack.json") &&
            beneath.contains(&"releases.json"),
        "{beneath:?}"
    );
    for (cells, href) in table(&stacks) {
        assert!(
            site.join("data/dataset-kinds/cloudformation")
                .join(&href)
                .exists(),
            "{cells:?} links {href}"
        );
    }
    Ok(())
}
