//! A large RDF file never stops a build. Whatever exceeds a limit is left
//! out, counted on the page of its file and reported as one quality issue;
//! everything else is published. `--strict` publishes the same and then
//! fails.
use {
    crate::site_fixture,
    anyhow::Result,
    scraper::Html,
    site_fixture::{page, texts},
    std::{
        collections::{HashMap, HashSet},
        fmt::Write,
        path::{Path, PathBuf},
    },
    tokio::process::Command,
};

const PREFIXES: &str =
    "@prefix ex: <https://example.org/v#> .\n@prefix rdfs: \
     <http://www.w3.org/2000/01/rdf-schema#> .\n";
/// No PDFs and diagrams: these tests are about the website, and about the
/// pages of files, which document what has no page of its own.
const OVERLAY: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                       .\n<urn:example:overlay> a ga:SiteOverlay ;\n    \
                       ga:omitOutput ga:ThingPages ;\n    ga:disableRenderer \
                       ga:OwlClassDiagramRenderer, ga:TypstRenderer .\n";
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

    /// The issues of `code` in the quality report.
    fn issues(&self, code: &str) -> Vec<String> {
        let report = self.site().join("quality-issues.html");
        if !report.exists() {
            // Without issues there is no report.
            return Vec::new();
        }
        let report = std::fs::read_to_string(report).unwrap();
        texts(
            &Html::parse_document(&report),
            &format!("#quality-{code} li.quality-issue"),
        )
    }

    /// Build `files` with `--strict`, which publishes the same site and then
    /// fails because of `code`.
    async fn fails_strictly(
        files: &[(&str, String)],
        code: &str,
    ) -> Result<()> {
        let strict = Self::new(files, &["--strict"]).await?;
        assert!(!strict.success, "{code} fails a strict build");
        assert!(
            strict.stderr.contains(&format!("error: {code}: ")) &&
                strict.stderr.contains("strict build failed"),
            "{}",
            strict.stderr
        );
        assert_eq!(strict.issues(code).len(), 1);
        assert!(strict.site().join("index.html").exists());
        Ok(())
    }

    /// A page of a build that succeeded and reports `code` once.
    fn reporting(&self, code: &str, route: &str) -> Html {
        assert!(self.success, "{}", self.stderr);
        assert_eq!(
            self.issues(code).len(),
            1,
            "{code}: {}",
            self.stderr
        );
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
    let mut pages = HashMap::new();
    for link in html.select(&scraper::Selector::parse("main a[href]").unwrap())
    {
        let href = link.value().attr("href").unwrap();
        if href.contains("://") {
            continue;
        }
        let (path, anchor) = href.split_once('#').unwrap_or((href, ""));
        let target = here.join(path);
        assert!(target.exists(), "{href}");
        if anchor.is_empty() {
            continue;
        }
        let target = if target.is_dir() {
            target.join("index.html")
        } else {
            target
        };
        // bounded: the pages of one test site.
        let anchors = pages.entry(target.clone()).or_insert_with(|| {
            let html = Html::parse_document(
                &std::fs::read_to_string(&target).unwrap(),
            );
            html.select(&scraper::Selector::parse("[id]").unwrap())
                .map(|node| node.value().attr("id").unwrap().to_owned())
                .collect::<HashSet<_>>()
        });
        assert!(anchors.contains(anchor), "{href}");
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

    Built::fails_strictly(&files, "rdf-page-too-many-subjects").await
}

#[tokio::test]
async fn a_page_stops_before_its_byte_limit() -> Result<()> {
    let mut turtle = berths(900, &"A long quay. ".repeat(160));
    // The table of predicates takes more room than one subject.
    for predicate in 0..100 {
        writeln!(
            turtle,
            "ex:b00000 ex:predicate{predicate:050} \"Quiet.\" ."
        )?;
    }
    let files = [("berths.ttl", turtle)];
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
    assert!(
        built.issues("rdf-page-too-large")[0].contains("ga:omitOutput"),
        "the advice fits a file that must stay as it is"
    );
    Built::fails_strictly(&files, "rdf-page-too-large").await?;

    // With a page for each berth nothing is left out.
    let overlay = OVERLAY.replace("ga:omitOutput ga:ThingPages ;", "");
    let built = Built::configured(&files, &overlay, &["--strict"]).await?;
    assert!(built.success, "{}", built.stderr);
    for berth in [0, 899] {
        let page = page(&built.site(), &format!("berth/b{berth:05}"));
        assert!(texts(&page, "main").join(" ").contains("A long quay."));
    }
    let html = page(&built.site(), "data/datasets/berths.ttl");
    assert_eq!(texts(&html, "main li a").len(), 900);
    Ok(())
}

/// The model that a class diagram is drawn from is stored with the page, and
/// is about as large as the drawing. No reader sees it.
#[tokio::test]
async fn the_models_of_class_diagrams_take_no_room_on_a_page() -> Result<()> {
    const BERTHS: usize = 28;
    let namespace =
        "https://example.org/ontologies/harbour-operations/vessels-and-berths/";
    let mut turtle = format!(
        "@prefix : <{namespace}> .\n@prefix owl: \
         <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: \
         <http://www.w3.org/2000/01/rdf-schema#> .\n<{namespace}> a \
         owl:Ontology ; rdfs:label \"Harbour operations\" .\n:hasPart a \
         owl:ObjectProperty ; rdfs:label \"has part\" .\n"
    );
    for berth in 0..BERTHS {
        writeln!(
            turtle,
            ":Berth{berth:05} a owl:Class ; rdfs:label \"Berth {berth:05}\" ; \
             rdfs:comment \"A place for one ship.\" ; rdfs:isDefinedBy \
             <{namespace}> ."
        )?;
        if berth > 0 {
            writeln!(
                turtle,
                ":Berth{berth:05} rdfs:subClassOf :Berth{:05} .",
                berth - 1
            )?;
        }
        for step in [2, 3, 5] {
            writeln!(
                turtle,
                ":Berth{berth:05} rdfs:subClassOf [ a owl:Restriction ; \
                 owl:onProperty :hasPart ; owl:someValuesFrom :Berth{:05} ] .",
                (berth * step + 1) % BERTHS
            )?;
        }
    }
    let overlay = "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                   .\n<urn:example:overlay> a ga:SiteOverlay ;\n    \
                   ga:disableRenderer ga:TypstRenderer .\n";
    let built =
        Built::configured(&[("harbour.ttl", turtle)], overlay, &[]).await?;
    assert!(built.success, "{}", built.stderr);
    assert!(
        built.issues("rdf-page-too-large").is_empty(),
        "{}",
        built.stderr
    );
    for berth in 0..BERTHS {
        assert!(
            built.mentions(&format!("Berth {berth:05}")),
            "{berth}"
        );
    }
    assert!(!built.mentions("not shown"));
    Ok(())
}

#[tokio::test]
async fn a_page_that_just_fits_beside_its_metadata_is_complete() -> Result<()> {
    // The subjects alone take more than 960 KiB of the page's 1 MiB.
    let files = [("berths.ttl", berths(200, &"d".repeat(4680)))];
    let built = Built::new(&files, &["--strict"]).await?;
    assert!(built.success, "{}", built.stderr);
    assert!(built.mentions("Berth 00199"));
    assert!(!built.mentions("not shown"));
    Ok(())
}

#[tokio::test]
async fn review_warnings_do_not_push_a_full_page_over_its_limit() -> Result<()>
{
    let mut turtle = berths(600, &"d".repeat(2200));
    for berth in 0..40 {
        // Competing labels, each repeated in a warning above its subject.
        writeln!(
            turtle,
            "ex:b{berth:05} rdfs:label \"{}\", \"{}\" .",
            "L".repeat(1500),
            "M".repeat(1500)
        )?;
    }
    let files = [("berths.ttl", turtle)];
    let built = Built::new(&files, &[]).await?;
    built.reporting("rdf-page-too-large", "data/datasets/berths.ttl");
    assert_eq!(
        built.issues("competing-source-annotations").len(),
        40
    );
    Ok(())
}

#[tokio::test]
async fn a_list_too_long_for_a_subject_is_reported() -> Result<()> {
    use {
        grapharch_collectors_rdf::RdfFile,
        grapharch_core::{
            Collector,
            dataset::Dataset,
            file_identity::testing::graph_writer,
        },
        grapharch_documentors_vocabulary::{
            AnnotatedTermDocumentor,
            skos::Decoration,
        },
        std::{collections::BTreeMap, sync::Arc},
    };
    let root = tempfile::tempdir()?;
    let path = root.path().join("quays.ttl");
    std::fs::write(
        &path,
        format!(
            "{PREFIXES}ex:quays a ex:Scheme ; rdfs:label \"Quays\" ; \
             rdfs:comment \"All quays.\" ."
        ),
    )?;
    let project = "urn:example:project";
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 4 * MIB)?;
    RdfFile::new(project, "urn:example:quays", path)?
        .collect(&writer)
        .await?;
    // As the documentor of a concept scheme adds its concepts.
    let list = "- A quay.\n".repeat(30 * 1024);
    AnnotatedTermDocumentor::new(
        dataset.clone(),
        dataset.snapshot_collected_for(project).await?,
        project,
        oxrdf::NamedNode::new("https://example.org/v#quays")?,
        "en",
        Arc::new(BTreeMap::new()),
        Arc::new(std::collections::HashSet::new()),
    )?
    .with_source_annotations()
    .with_arrangement(Decoration {
        body: format!("\n\n**Concepts in this scheme**\n\n{list}"),
        ..Decoration::default()
    })
    .topic()
    .await?
    .write(&writer)
    .await?;
    drop(writer);
    worker.await??;
    let ga = "https://ekgf.org/ontology/grapharch#";
    let sh = "http://www.w3.org/ns/shacl#";
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?message ?severity ?body WHERE {{ GRAPH ?g {{ \
             ?issue <{sh}sourceConstraintComponent> \
             <{ga}RdfSubjectTooManyFacts> ; <{sh}resultSeverity> ?severity ; \
             <{sh}resultMessage> ?message }} GRAPH ?h {{ ?fragment <{ga}body> \
             ?body FILTER(CONTAINS(?body, \"RDF predicate\")) }} }}"
        ))
        .await?;
    let row = rows.next().await?.expect("the list is reported");
    assert!(row["severity"].to_string().contains("Violation"));
    for text in ["message", "body"] {
        assert!(
            row[text]
                .to_string()
                .contains("the related terms are not shown"),
            "{}",
            row[text]
        );
    }
    let body = row["body"].to_string();
    assert!(body.contains("All quays."), "{body}");
    assert!(rows.next().await?.is_none());
    Ok(())
}

#[tokio::test]
async fn an_issue_raised_to_an_error_fails_a_strict_build_wherever_it_is()
-> Result<()> {
    // More informational findings than a report lists come first.
    let unnamed = |prefix: &str| {
        (0..1024).fold(PREFIXES.to_owned(), |mut turtle, berth| {
            writeln!(
                turtle,
                "ex:{prefix}{berth:04} a ex:Berth ; rdfs:label \"Berth\" ."
            )
            .unwrap();
            turtle
        })
    };
    let files = [
        ("a.ttl", unnamed("a")),
        ("b.ttl", unnamed("b")),
        (
            "z.ttl",
            "<https://zzz.example/1> a <https://zzz.example/Berth> ; \
             <http://www.w3.org/2000/01/rdf-schema#comment> \"No label.\" .\n"
                .to_owned(),
        ),
    ];
    let overlay = OVERLAY.replace(
        "ga:TypstRenderer .",
        "ga:TypstRenderer ;\n    ga:issueSeverity [ ga:issueCode \
         \"missing-source-label\" ; ga:issueLevel ga:Error ] .",
    );
    let built = Built::configured(&files, &overlay, &["--strict"]).await?;
    assert!(!built.success, "{}", built.stderr);
    assert_eq!(built.issues("missing-source-label").len(), 1);
    assert_eq!(built.issues("quality-issues-not-listed").len(), 1);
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
    let files = [("harbour.ttl", many)];
    let built = Built::new(&files, &[]).await?;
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
    Built::fails_strictly(&files, "rdf-subject-too-many-facts").await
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
    assert!(built.success, "{}", built.stderr);
    assert_eq!(
        built.issues("rdf-subject-too-many-facts").len(),
        2
    );
    let log = page(&built.site(), "data/datasets/log.ttl");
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
    let files = [
        ("berths.ttl", berths),
        ("quay.ttl", self::berths(2, "Small.")),
    ];
    let built = Built::new(&files, &[]).await?;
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
    Built::fails_strictly(&files, "rdf-file-too-large").await
}

#[tokio::test]
async fn a_json_ld_file_beyond_the_read_limit_says_so_on_its_page() -> Result<()>
{
    let note = "n".repeat(900);
    let (mut json, _) = above_file_limit(
        "{\"@context\":{\"ex\":\"https://example.org/v#\"},\"@graph\":[{}",
        |berth| {
            format!(
                ",{{\"@id\":\"ex:b{berth}\",\"@type\":\"ex:Berth\",\"ex:note\"\
                 :\"{note}\"}}"
            )
        },
    );
    json.push_str("]}");
    let built = Built::new(&[("berths.jsonld", json)], &[]).await?;
    let html = built.reporting(
        "rdf-file-too-large",
        "data/datasets/berths.jsonld",
    );
    assert!(
        texts(&html, "main")
            .join(" ")
            .contains("its statements are not documented")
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
async fn the_terms_of_a_large_ontology_follow_on_more_pages() -> Result<()> {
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
    for code in ["rdf-page-too-many-subjects", "rdf-page-too-large"] {
        assert!(
            built.issues(code).is_empty(),
            "{code}: {}",
            built.stderr
        );
    }
    assert!(!built.mentions("subjects are not shown"));
    let home = "ontologies/harbour/";
    let home = [home, "data/ontologies/harbour/", "data/ontologies/v/"]
        .into_iter()
        .find(|route| built.site().join(route).join("index.html").exists())
        .expect("the page of the ontology");
    let list = page(&built.site(), home);
    let items = scraper::Selector::parse("main li").unwrap();
    let anchor = scraper::Selector::parse("[id^='term:']").unwrap();
    let link = scraper::Selector::parse("a[href]").unwrap();
    let mut listed = HashSet::new();
    for item in list.select(&items) {
        let Some(anchor) = item.select(&anchor).next() else {
            continue
        };
        let id = anchor.value().id().unwrap().to_owned();
        let href = item
            .select(&link)
            .next()
            .unwrap_or_else(|| panic!("{id} leads to its term"))
            .value()
            .attr("href")
            .unwrap();
        // The address of the term on the file's page leads to its own page.
        let (part, heading) = href.split_once('#').expect("an anchor");
        assert!(part.contains("terms-"), "{href}");
        listed.insert((id, heading.to_owned(), part.to_owned()));
    }
    // The 1,200 classes and their parent; the ontology itself is a term too.
    assert!(
        listed.len() > 1200,
        "{} terms are listed",
        listed.len()
    );
    let any_id = scraper::Selector::parse("[id]").unwrap();
    for part in listed
        .iter()
        .map(|(_, _, part)| part)
        .collect::<HashSet<_>>()
    {
        let file = built.site().join(home).join(part).join("index.html");
        let shown = Html::parse_document(&std::fs::read_to_string(&file)?);
        let ids: HashSet<_> = shown
            .select(&any_id)
            .filter_map(|element| element.value().id())
            .collect();
        for (id, heading, _) in listed.iter().filter(|(_, _, on)| on == part) {
            assert!(ids.contains(id.as_str()), "{id} is on {part}");
            assert!(
                ids.contains(heading.as_str()),
                "{heading} is on {part}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn more_terms_than_a_list_holds_are_documented_and_reported() -> Result<()>
{
    let count = 8300;
    let mut ontology =
        format!("{PREFIXES}@prefix owl: <http://www.w3.org/2002/07/owl#> .\n");
    for class in 0..count {
        writeln!(
            ontology,
            "ex:C{class:04} a owl:Class ; rdfs:label \"Class {class:04}\" ; \
             rdfs:comment \"A class.\" ."
        )?;
    }
    let built = Built::new(&[("harbour.ttl", ontology)], &[]).await?;
    assert!(built.success, "{}", built.stderr);
    assert_eq!(built.issues("rdf-terms-not-listed").len(), 1);
    assert!(built.issues("rdf-page-too-many-subjects").is_empty());
    assert!(
        built.mentions(&format!("id=\"term:C{}\"", count - 1)),
        "the last class is documented"
    );
    Ok(())
}

#[tokio::test]
async fn an_oversized_git_blob_is_reported_and_never_a_hint() -> Result<()> {
    use {
        grapharch_collectors_git::git,
        grapharch_core::{
            dataset::Dataset,
            file_identity::testing::graph_writer,
        },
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
    let scan = git::current_commit(&root, project).await?;
    let collector = scan
        .blob(Path::new("berths.ttl"))
        .await?
        .rdf_collector("urn:example:berths", true)?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 4 * MIB)?;
    collector.collect(&writer).await?;
    drop(writer);
    worker.await??;
    let mut rows = dataset
        .select(
            "SELECT ?message WHERE { GRAPH ?g { ?issue \
             <http://www.w3.org/ns/shacl#sourceConstraintComponent> \
             <https://ekgf.org/ontology/grapharch#RdfFileTooLarge> ; \
             <http://www.w3.org/ns/shacl#resultMessage> ?message } }"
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

#[tokio::test]
async fn a_large_ontology_lists_its_terms_and_its_things() -> Result<()> {
    let mut ontology =
        format!("{PREFIXES}@prefix owl: <http://www.w3.org/2002/07/owl#> .\n");
    for class in 0..1100 {
        writeln!(
            ontology,
            "ex:C{class:04} a owl:Class ; rdfs:label \"Class {class:04}\" ; \
             rdfs:comment \"A class.\" ."
        )?;
    }
    for berth in ["North", "South"] {
        writeln!(
            ontology,
            "ex:{berth}Quay a ex:C0000 ; rdfs:label \"{berth} quay\" ; \
             rdfs:comment \"A quiet berth.\" ."
        )?;
    }
    let overlay = OVERLAY.replace("ga:omitOutput ga:ThingPages ;", "");
    let built =
        Built::configured(&[("harbour.ttl", ontology)], &overlay, &[]).await?;
    assert!(built.success, "{}", built.stderr);
    let home = std::fs::read_dir(built.site().join("data/ontologies"))?
        .map(|entry| entry.unwrap().path())
        .find(|path| path.join("terms-2/index.html").exists())
        .expect("the terms are on two pages");
    assert!(!home.join("instances").exists());
    let html = std::fs::read_to_string(home.join("index.html"))?;
    let home = Html::parse_document(&html);
    let headings = texts(&home, "main h2");
    let place = |name: &str| {
        headings
            .iter()
            .position(|heading| heading == name)
            .unwrap_or_else(|| panic!("{name}: {headings:?}"))
    };
    assert!(place("1100 terms") < place("2 instances"));
    let links = texts(&home, "main li a");
    for name in ["Class 0000", "Class 1099", "North quay", "South quay"] {
        assert!(links.iter().any(|link| link == name), "{name}");
    }
    assert!(!html.contains("A quiet berth."));
    Ok(())
}
