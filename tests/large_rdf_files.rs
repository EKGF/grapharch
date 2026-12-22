//! A large RDF file never stops a build. Whatever exceeds a limit is left
//! out, counted on the page of its file and reported as one quality issue;
//! everything else is published. `--strict` publishes the same and then
//! fails.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    scraper::Html,
    site_fixture::{page, texts},
    std::{
        fmt::Write,
        path::{Path, PathBuf},
    },
    tokio::process::Command,
};

const PREFIXES: &str =
    "@prefix ex: <https://example.org/v#> .\n@prefix rdfs: \
     <http://www.w3.org/2000/01/rdf-schema#> .\n";
/// No PDFs and diagrams: these tests are about the website.
const OVERLAY: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                       .\n<urn:example:overlay> a ga:SiteOverlay ;\n    \
                       ga:disableRenderer ga:OwlClassDiagramRenderer, \
                       ga:TypstRenderer .\n";
const MIB: usize = 1024 * 1024;

struct Built {
    root:    tempfile::TempDir,
    success: bool,
    stderr:  String,
}

impl Built {
    /// Build `files` beside a home page, with `arguments`.
    async fn new(files: &[(&str, String)], arguments: &[&str]) -> Result<Self> {
        Self::configured(files, OVERLAY, arguments).await
    }

    async fn configured(
        files: &[(&str, String)],
        overlay: &str,
        arguments: &[&str],
    ) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        let home = "# Home\n\nThe berths follow.\n".to_owned();
        let overlay = overlay.to_owned();
        for (path, text) in files
            .iter()
            .chain(&[("index.md", home), (".grapharch/project.ttl", overlay)])
        {
            let path = source.join(path);
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, text)?;
        }
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .args(arguments)
            .arg(&source)
            .arg("--output")
            .arg(root.path().join("output"))
            .output()
            .await?;
        Ok(Self {
            root,
            success: result.status.success(),
            stderr: String::from_utf8_lossy(&result.stderr).into_owned(),
        })
    }

    fn site(&self) -> PathBuf { self.root.path().join("output/site") }

    /// Whether any page but the quality report mentions `text`.
    fn mentions(&self, text: &str) -> bool {
        fn walk(directory: &Path, text: &str) -> bool {
            std::fs::read_dir(directory).unwrap().any(|entry| {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    return walk(&path, text);
                }
                path.extension()
                    .is_some_and(|extension| extension == "html") &&
                    !path.ends_with("quality-issues.html") &&
                    std::fs::read_to_string(&path).unwrap().contains(text)
            })
        }
        walk(&self.site(), text)
    }

    /// A page of a build that succeeded and reports `code` once.
    fn reporting(&self, code: &str, route: &str) -> Html {
        assert!(self.success, "{}", self.stderr);
        let report =
            std::fs::read_to_string(self.site().join("quality-issues.html"))
                .unwrap();
        assert!(report.contains(code), "{code}: {}", self.stderr);
        assert!(
            texts(&page(&self.site(), ""), "main p")
                .contains(&"The berths follow.".to_owned())
        );
        page(&self.site(), route)
    }
}

/// `count` berths, each naming the next, with `text` as description.
fn berths(count: usize, text: &str) -> String {
    let mut turtle = PREFIXES.to_owned();
    for berth in 0..count {
        writeln!(
            turtle,
            "ex:b{berth:05} a ex:Berth ; rdfs:label \"Berth {berth:05}\" ; \
             rdfs:comment \"{text}\" ; ex:next ex:b{:05} .",
            (berth + 1) % count
        )
        .unwrap();
    }
    turtle
}

/// Every link within the site leads to a page and an anchor on it.
fn assert_links(site: &Path, route: &str) {
    let html = page(site, route);
    let here = site.join(route);
    for link in html.select(&scraper::Selector::parse("main a[href]").unwrap())
    {
        let href = link.value().attr("href").unwrap();
        if href.contains("://") {
            continue;
        }
        let (path, anchor) = href.split_once('#').unwrap_or((href, ""));
        let target = here.join(path);
        assert!(target.exists(), "{href}");
        if !anchor.is_empty() && path.is_empty() {
            assert!(
                html.select(
                    &scraper::Selector::parse(&format!("[id=\"{anchor}\"]"))
                        .unwrap()
                )
                .next()
                .is_some(),
                "{href}"
            );
        }
    }
}

#[tokio::test]
async fn subjects_beyond_a_page_are_counted_and_their_links_still_lead_there()
-> Result<()> {
    let ships = format!(
        "{PREFIXES}ex:ship a ex:Ship ; rdfs:label \"Aurora\" ; rdfs:comment \
         \"A ship.\" ; ex:at ex:b01400, <urn:example:quay:1400>, ex:b00001 .\n"
    );
    let mut many = berths(1500, "A berth.");
    many.push_str(
        "<urn:example:quay:1400> a ex:Quay ; rdfs:label \"Last quay\" .\n",
    );
    let files = [("berths.ttl", many), ("ships.ttl", ships)];
    let built = Built::new(&files, &[]).await?;
    let berths = built.reporting(
        "rdf-page-too-many-subjects",
        "data/datasets/berths.ttl",
    );
    let headings = texts(&berths, "main h3, main h4").join("\n");
    assert!(headings.contains("Berth 00000"), "{headings}");
    assert!(headings.contains("Berth 01023"), "{headings}");
    assert!(!headings.contains("Berth 01024"));
    let text = texts(&berths, "main").join(" ");
    assert!(
        text.contains("477 subjects are not shown"),
        "{text:.3000}"
    );
    assert!(text.contains("1501 subjects"));
    // The file's own metadata stays.
    assert!(text.contains("Distribution") && text.contains("statements"));
    assert_links(&built.site(), "data/datasets/berths.ttl");
    assert_links(&built.site(), "data/datasets/ships.ttl");
    let ships = page(&built.site(), "data/datasets/ships.ttl");
    for omitted in ["ex:b01400", "urn:example:quay:1400"] {
        assert!(
            ships
                .select(&scraper::Selector::parse("main a").unwrap())
                .any(|link| {
                    link.text().collect::<String>() == omitted &&
                        link.value().attr("href").unwrap().contains(
                            "berths.ttl/#477-subjects-are-not-shown",
                        )
                }),
            "{omitted} leads to the note"
        );
    }
    assert!(!built.stderr.contains("unresolved-reference"));

    let strict = Built::new(&files, &["--strict"]).await?;
    assert!(!strict.success);
    assert!(
        strict.stderr.contains("strict build failed"),
        "{}",
        strict.stderr
    );
    assert!(strict.site().join("index.html").exists());
    Ok(())
}

#[tokio::test]
async fn a_page_stops_before_its_byte_limit() -> Result<()> {
    let files = [(
        "berths.ttl",
        berths(900, &"A long quay. ".repeat(160)),
    )];
    let built = Built::new(&files, &[]).await?;
    let html =
        built.reporting("rdf-page-too-large", "data/datasets/berths.ttl");
    let shown = texts(&html, "main h4")
        .iter()
        .chain(&texts(&html, "main h3"))
        .filter(|heading| heading.starts_with("Berth "))
        .count();
    assert!((300..900).contains(&shown), "{shown}");
    let text = texts(&html, "main").join(" ");
    assert!(
        text.contains(&format!("{} subjects are not shown", 900 - shown)),
        "{shown}"
    );
    Ok(())
}

#[tokio::test]
async fn facts_beyond_a_subject_are_counted_and_its_label_is_kept() -> Result<()>
{
    let mut many = format!(
        "{PREFIXES}ex:harbour a ex:Harbour ; rdfs:label \"North harbour\" ; \
         rdfs:comment \"Where the ships are.\" .\n"
    );
    for berth in 0..12_000 {
        // Sorts before rdfs:label, which must not be crowded out.
        writeln!(many, "ex:harbour ex:berth ex:b{berth:05} .")?;
    }
    let built = Built::new(&[("harbour.ttl", many)], &[]).await?;
    let html = built.reporting(
        "rdf-subject-too-many-facts",
        "data/datasets/harbour.ttl",
    );
    let text = texts(&html, "main").join(" ");
    assert!(text.contains("North harbour"));
    assert!(text.contains("Where the ships are."));
    let shown = text.matches("ex:b0").count() + text.matches("ex:b1").count();
    assert!(shown > 1000, "{shown}");
    assert!(
        text.contains(&format!(
            "{} of 12003 facts are not shown",
            12_000 - shown
        )),
        "{shown}"
    );
    Ok(())
}

#[tokio::test]
async fn a_very_long_text_or_list_does_not_stop_a_build() -> Result<()> {
    let list = (0..5000).fold(String::new(), |mut list, item| {
        write!(list, " {item}").unwrap();
        list
    });
    let files = [
        (
            "log.ttl",
            format!(
                "{PREFIXES}ex:log a ex:Log ; rdfs:label \"Harbour log\" ; \
                 rdfs:comment \"{}\" .\n",
                "Tide. ".repeat(100_000)
            ),
        ),
        (
            "list.ttl",
            format!(
                "{PREFIXES}ex:list a ex:List ; rdfs:label \"Tide list\" ; \
                 rdfs:comment \"Tides.\" ; ex:tides ({list} ) .\n"
            ),
        ),
    ];
    let built = Built::new(&files, &[]).await?;
    let log = built.reporting(
        "rdf-subject-too-many-facts",
        "data/datasets/log.ttl",
    );
    assert!(texts(&log, "main").join(" ").contains("not shown"));
    let list = page(&built.site(), "data/datasets/list.ttl");
    let text = texts(&list, "main").join(" ");
    assert!(text.contains("Tide list") && text.contains("1 of 4 facts"));
    Ok(())
}

/// Text of more than 8 MiB that `line` repeats, each with its number.
fn above_file_limit(
    head: &str,
    line: impl Fn(usize) -> String,
) -> (String, usize) {
    let mut text = head.to_owned();
    let mut count = 0;
    while text.len() <= 8 * MIB {
        text.push_str(&line(count));
        count += 1;
    }
    (text, count)
}

#[tokio::test]
async fn a_file_beyond_the_read_limit_keeps_its_page_and_its_count()
-> Result<()> {
    let comment = "A berth with a long description. ".repeat(30);
    let (berths, count) = above_file_limit(PREFIXES, |berth| {
        format!("ex:b{berth} a ex:Berth ; rdfs:comment \"{comment}\" .\n")
    });
    let built = Built::new(
        &[
            ("berths.ttl", berths),
            ("quay.ttl", self::berths(2, "Small.")),
        ],
        &[],
    )
    .await?;
    let html =
        built.reporting("rdf-file-too-large", "data/datasets/berths.ttl");
    let text = texts(&html, "main").join(" ");
    assert!(
        text.contains(&format!("{} statements", count * 2)),
        "{text:.2000}"
    );
    assert!(text.contains("not documented"), "{text:.2000}");
    assert!(
        texts(
            &page(&built.site(), "data/datasets/quay.ttl"),
            "main"
        )
        .join(" ")
        .contains("Berth 00001")
    );
    Ok(())
}

#[tokio::test]
async fn an_owl_document_beyond_the_read_limit_is_reported() -> Result<()> {
    let (mut ontology, _) = above_file_limit(
        "Prefix(ex:=<https://example.org/v#>)\nOntology(<https://example.org/v>\n",
        |class| format!("Declaration(Class(ex:VeryLongClassName{class:060}))\n"),
    );
    ontology.push_str(")\n");
    let built = Built::new(&[("harbour.ofn", ontology)], &[]).await?;
    built.reporting("rdf-file-too-large", "");
    Ok(())
}

#[tokio::test]
async fn a_large_file_among_use_cases_is_reported_not_cut() -> Result<()> {
    let (berths, count) = above_file_limit(PREFIXES, |berth| {
        format!(
            "ex:b{berth} a ex:Berth ; rdfs:label \"Berth {berth:0900}\" .\n"
        )
    });
    let built = Built::new(
        &[
            (
                "operations/use-case.ttl",
                format!(
                    "{PREFIXES}@prefix uc: \
                     <https://ekgf.org/ontology/use-case#> .\nex:operations a \
                     uc:UseCase ; rdfs:label \"Operations\" ; rdfs:comment \
                     \"The quay.\" .\n"
                ),
            ),
            ("operations/berths.ttl", berths),
        ],
        &[],
    )
    .await?;
    let files =
        built.reporting("rdf-file-too-large", "data/datasets/use-cases");
    let text = texts(&files, "main").join(" ");
    assert!(
        text.contains(&(count * 2).to_string()),
        "the whole file is counted: {text:.2000}"
    );
    assert!(
        built
            .site()
            .join("uc/use-case/operations/index.html")
            .exists()
    );
    Ok(())
}

#[tokio::test]
async fn an_ontology_larger_than_a_page_is_published_in_part() -> Result<()> {
    let mut ontology = format!(
        "{PREFIXES}@prefix owl: <http://www.w3.org/2002/07/owl#> \
         .\n<https://example.org/v> a owl:Ontology ; rdfs:label \"Harbour\" ; \
         rdfs:comment \"The harbour.\" .\nex:Top a owl:Class ; rdfs:label \
         \"Top\" ; rdfs:comment \"The top.\" .\n"
    );
    // More direct subclasses than one class diagram selects.
    for class in 0..1200 {
        writeln!(
            ontology,
            "ex:C{class:04} a owl:Class ; rdfs:subClassOf ex:Top ; rdfs:label \
             \"Class {class:04}\" ; rdfs:comment \"A class.\" ; \
             rdfs:isDefinedBy <https://example.org/v> ."
        )?;
    }
    let built = Built::configured(
        &[("harbour.ttl", ontology)],
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
         .\n<urn:example:overlay> a ga:SiteOverlay ;\n    ga:disableRenderer \
         ga:TypstRenderer .\n",
        &[],
    )
    .await?;
    assert!(built.success, "{}", built.stderr);
    let report =
        std::fs::read_to_string(built.site().join("quality-issues.html"))?;
    assert!(
        report.contains("rdf-page-too-"),
        "{}",
        built.stderr
    );
    assert!(
        built.mentions("subjects are not shown") &&
            built.mentions("Class 0001")
    );
    Ok(())
}

#[tokio::test]
async fn an_oversized_git_blob_is_reported_and_never_a_hint() -> Result<()> {
    use {
        grapharch_collector_scanner::git,
        grapharch_core::{dataset::Dataset, writer::GraphWriter},
    };
    let directory = tempfile::tempdir()?;
    let root = async_fs_io::canonicalize(directory.path()).await?;
    let (berths, _) = above_file_limit(PREFIXES, |berth| {
        format!("ex:b{berth} rdfs:label \"Berth {berth:0900}\" .\n")
    });
    std::fs::write(root.join("berths.ttl"), berths)?;
    for arguments in [&["init", "--quiet"][..], &["add", "berths.ttl"], &[
        "commit",
        "--quiet",
        "-m",
        "Add berths",
    ]] {
        let status = Command::new("git")
            .args([
                "-c",
                "user.name=Example",
                "-c",
                "user.email=example@example.test",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(arguments)
            .current_dir(&root)
            .status()
            .await?;
        assert!(status.success(), "{arguments:?}");
    }
    let project = "urn:example:project";
    let scan = git::local_commit(&root, project, None).await?;
    let collector = scan
        .blob(Path::new("berths.ttl"))
        .await?
        .rdf_collector("urn:example:berths", true)?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 8, 4 * MIB)?;
    collector.collect(&writer).await?;
    drop(writer);
    worker.await??;
    let mut rows = dataset
        .select(
            "SELECT ?message WHERE { GRAPH ?g { ?issue \
             <https://ekgf.org/ontology/grapharch#code> \
             \"rdf-file-too-large\" ; \
             <https://ekgf.org/ontology/grapharch#message> ?message } }"
                .to_owned(),
        )
        .await?;
    let row = rows.next().await?.expect("one issue");
    assert!(row["message"].to_string().contains("berths.ttl has"));
    assert!(rows.next().await?.is_none());

    // Only a file named as the hints must be readable.
    let path = root.join("berths.ttl");
    let paths = [path];
    let selected = Some(Path::new("berths.ttl"));
    let error = git::hints::discover_files(&root, &paths, selected)
        .await
        .err()
        .unwrap();
    assert!(
        format!("{error:#}").contains("berths.ttl"),
        "{error:#}"
    );
    if let Err(error) = git::hints::discover_files(&root, &paths, None).await {
        // No file is left to declare any.
        assert!(
            !format!("{error:#}").contains("berths.ttl"),
            "{error:#}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn more_labels_than_a_review_lists_do_not_stop_a_build() -> Result<()> {
    let mut quay = format!(
        "{PREFIXES}ex:quay a ex:Quay ; rdfs:comment \"A quay.\" ; rdfs:label \
         \"Quay\""
    );
    for label in 0..300 {
        write!(quay, ", \"Quay {label}\"")?;
    }
    quay.push_str(" .\n");
    let built = Built::new(&[("quay.ttl", quay)], &[]).await?;
    built.reporting(
        "competing-source-annotations",
        "data/datasets/quay.ttl",
    );
    let graph = std::fs::read_to_string(
        built.root.path().join("output/documentation.nq"),
    )?;
    assert!(graph.contains("Further values are not listed here."));
    Ok(())
}

#[tokio::test]
async fn an_error_is_listed_before_any_number_of_review_findings() -> Result<()>
{
    let mut undescribed = PREFIXES.to_owned();
    for dock in 0..1000 {
        writeln!(
            undescribed,
            "ex:d{dock:05} a rdfs:Class ; rdfs:label \"Dock {dock:05}\" ."
        )?;
    }
    let files = [
        ("berths.ttl", berths(1500, "A berth.")),
        ("docks.ttl", undescribed.clone()),
        ("yards.ttl", undescribed.replace("ex:d", "ex:y")),
    ];
    let built = Built::new(&files, &[]).await?;
    built.reporting(
        "rdf-page-too-many-subjects",
        "data/datasets/berths.ttl",
    );
    built.reporting(
        "quality-issues-not-listed",
        "data/datasets/berths.ttl",
    );
    Ok(())
}
