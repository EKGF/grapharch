//! Source problems of the Data section and site chrome are quality issues
//! with a fallback: the site is always produced. A lenient build succeeds
//! and reports each issue; `--strict=warning` writes the same site and then
//! fails.
use {
    anyhow::Result,
    grapharch::publication::{
        build_policy::BuildPolicy,
        diagnostics::Severity,
        render::{PublishOutcome, Publisher},
        website,
    },
    std::path::Path,
    tokio::process::Command,
};

const PREFIXES: &str = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                        @prefix vann: <http://purl.org/vocab/vann/> .\n";

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn ontology(iri: &str, label: &str, prefix: Option<&str>) -> String {
    let prefix = prefix.map_or_else(String::new, |prefix| {
        format!(" ; vann:preferredNamespacePrefix \"{prefix}\"")
    });
    format!(
        "{PREFIXES}<{iri}> a owl:Ontology ; rdfs:label \"{label}\"@en{prefix} \
         .\n<{iri}Thing> a owl:Class ; rdfs:label \"thing\"@en ; \
         rdfs:isDefinedBy <{iri}> .\n"
    )
}

fn defined_by(class: &str, ontologies: &[&str]) -> String {
    let mut body = String::from(PREFIXES);
    for (index, ontology) in ontologies.iter().enumerate() {
        body.push_str(&format!(
            "<{class}{index}> a owl:Class ; rdfs:label \"term {index}\"@en ; \
             rdfs:isDefinedBy <{ontology}> .\n"
        ));
    }
    body
}

/// One zero-configuration case: its source files, its issue code, and a
/// page the fallback still publishes.
struct Case {
    code:  &'static str,
    files: Vec<(&'static str, String)>,
    page:  &'static str,
}

fn cases() -> Vec<Case> {
    let many = (0..70)
        .map(|index| format!("https://example.test/undeclared/{index}/"))
        .collect::<Vec<_>>();
    vec![
        Case {
            code:  "colliding-data-route",
            files: vec![
                (
                    ".grapharch/project.ttl",
                    "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                     .\n<urn:example:overlay> a ga:SiteOverlay ;\n  \
                     ga:filePermalink [ ga:sourcePath \"ontology/a.ttl\" ; \
                     ga:permalink \"/same/\" ] ,\n  [ ga:sourcePath \
                     \"ontology/b.ttl\" ; ga:permalink \"/same/\" ] .\n"
                        .to_owned(),
                ),
                (
                    "ontology/a.ttl",
                    ontology("https://example.test/a/", "A", None),
                ),
                (
                    "ontology/b.ttl",
                    ontology("https://example.test/b/", "B", None),
                ),
            ],
            page:  "same-2/index.html",
        },
        Case {
            code:  "duplicate-ontology-declaration",
            files: vec![
                (
                    "ontology/a.ttl",
                    ontology("https://example.test/same/", "First", None),
                ),
                (
                    "ontology/b.ttl",
                    format!(
                        "{PREFIXES}<https://example.test/same/> a \
                         owl:Ontology .\n<https://example.test/same/Other> a \
                         owl:Class ; rdfs:label \"other\"@en ; \
                         rdfs:isDefinedBy <https://example.test/same/> .\n"
                    ),
                ),
            ],
            page:  "data/ontologies/ontology-a/index.html",
        },
        Case {
            code:  "undeclared-ontology",
            files: vec![(
                "ontology/terms.ttl",
                defined_by("https://example.test/terms/T", &[
                    "https://example.test/missing/",
                ]),
            )],
            page:  "index.html",
        },
        Case {
            code:  "ambiguous-ontology-membership",
            files: vec![
                (
                    "ontology/a.ttl",
                    ontology("https://example.test/a/", "A", None),
                ),
                (
                    "ontology/b.ttl",
                    ontology("https://example.test/b/", "B", None),
                ),
                (
                    "ontology/shared.ttl",
                    defined_by("https://example.test/shared/T", &[
                        "https://example.test/a/",
                        "https://example.test/b/",
                    ]),
                ),
            ],
            page:  "data/ontologies/ontology-a/index.html",
        },
        Case {
            code:  "too-many-defining-ontologies",
            files: vec![(
                "ontology/many.ttl",
                defined_by(
                    "https://example.test/many/T",
                    &many.iter().map(String::as_str).collect::<Vec<_>>(),
                ),
            )],
            page:  "index.html",
        },
    ]
}

async fn build(root: &Path, extra: &[&str]) -> Result<std::process::Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(root.join("source"))
        .arg("--output")
        .arg(root.join("output"))
        .arg("--offline")
        .args(extra)
        .output()
        .await?)
}

fn fixture(case: &Case) -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    write(
        root.path(),
        "source/index.md",
        "# Home\n\nThe models.\n",
    );
    for (path, body) in &case.files {
        write(root.path(), &format!("source/{path}"), body);
    }
    Ok(root)
}

#[tokio::test]
async fn data_section_problems_are_quality_issues_with_a_fallback() -> Result<()>
{
    for case in cases() {
        let root = fixture(&case)?;
        let lenient = build(root.path(), &[]).await?;
        let stderr = String::from_utf8_lossy(&lenient.stderr);
        assert!(
            lenient.status.success(),
            "{}: {stderr}",
            case.code
        );
        assert!(
            stderr.contains(case.code),
            "{}: {stderr}",
            case.code
        );
        let site = root.path().join("output/site");
        assert!(
            site.join(case.page).is_file(),
            "{}: the fallback publishes {}",
            case.code,
            case.page
        );
        let report = std::fs::read_to_string(site.join("quality-issues.html"))?;
        assert!(
            report.contains(case.code),
            "{}: {report}",
            case.code
        );

        let strict = build(root.path(), &["--strict=warning"]).await?;
        assert!(!strict.status.success(), "{}", case.code);
        assert!(
            site.join(case.page).is_file(),
            "{}: a failed strict build still writes the site",
            case.code
        );
    }
    Ok(())
}

/// A colliding route keeps the first file's route and publishes the second
/// at the first free numbered route beside it.
#[tokio::test]
async fn a_colliding_route_takes_a_numbered_route() -> Result<()> {
    let case = cases().remove(0);
    let root = fixture(&case)?;
    let result = build(root.path(), &[]).await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let site = root.path().join("output/site");
    let first = std::fs::read_to_string(site.join("same/index.html"))?;
    let second = std::fs::read_to_string(site.join("same-2/index.html"))?;
    assert!(first.contains("ontology/a.ttl") || first.contains(">A<"));
    assert!(second.contains("ontology/b.ttl") || second.contains(">B<"));
    Ok(())
}

const CONFIGURED: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; ga:scope <urn:scope>; ga:target <urn:target> .
<urn:scope> a ga:Scope .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:profile> a ga:Profile; ga:omitChapter ga:SpecsChapter, "Data" .
"#;

const HARBOUR: &str = r#"@prefix hb: <https://example.test/harbour/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix vann: <http://purl.org/vocab/vann/> .
hb: a owl:Ontology ; rdfs:label "Harbour ontology"@en ;
  vann:preferredNamespacePrefix "hb" ;
  vann:preferredNamespaceUri "https://example.test/harbour/" ;
  dct:description "Berths."@en ; dct:modified "2026-05-04" ;
  <http://www.w3.org/2004/02/skos/core#scopeNote> "A draft."@en ;
  rdfs:comment "Berths and moorings."@en .
hb:Berth a owl:Class ; rdfs:label "berth"@en ;
  dct:description "A place where a vessel moors."@en ; rdfs:isDefinedBy hb: .
"#;

/// A configured website whose profile omits sections it cannot and which
/// has no title keeps the Data section and names a fallback publisher.
#[tokio::test]
async fn configured_site_problems_are_quality_issues() -> Result<()> {
    for (policy, passes) in [
        (BuildPolicy::Lenient, true),
        (
            BuildPolicy::Strict { threshold: Severity::Warning },
            false,
        ),
    ] {
        let source = tempfile::tempdir()?;
        let definitions = source.path().join("project.ttl");
        tokio::fs::write(&definitions, CONFIGURED).await?;
        write(
            source.path(),
            "index.md",
            "---\ntitle: Home\npermalink: /\n---\n# Home\n\nHome.\n",
        );
        write(source.path(), "ontology/harbour.ttl", HARBOUR);
        let collected = website::collect(
            source.path(),
            &definitions,
            "urn:project",
            "urn:target",
            2,
        )
        .await?;
        let output = tempfile::tempdir()?;
        let PublishOutcome::Published(publication) =
            Publisher::new(collected.dataset)
                .with_edition(
                    grapharch::publication::pdf_name::Edition::Default,
                )
                .with_policy(policy)
                .render(&collected.plan, output.path())
                .await?
        else {
            panic!("publication expected")
        };
        let site = &publication.directory;
        assert!(
            site.join("data/ontologies/hb/index.html").is_file(),
            "the Data section is kept"
        );
        let report = std::fs::read_to_string(site.join("quality-issues.html"))?;
        for code in ["invalid-omitted-chapter", "missing-site-title"] {
            assert!(report.contains(code), "{code}: {report}");
        }
        assert_eq!(
            publication.conclude().is_ok(),
            passes,
            "{policy:?}"
        );
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Two published specifications sharing a slug, and so a Specs route: the
/// first in display order is listed, the other is skipped and reported.
#[tokio::test]
async fn a_shared_specification_slug_keeps_the_first() -> Result<()> {
    let root = tempfile::tempdir()?;
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/chapters/specs-family"),
        &root.path().join("source"),
    );
    let definitions = root.path().join("source/docs/publishing/family.ttl");
    let mut body = std::fs::read_to_string(&definitions)?;
    body.push_str(
        "<urn:test:project> ga:target <urn:test:again> .\n<urn:test:again> \
         a ga:Target ; dct:title \"Finance again\" ; dct:description \"A \
         second specification.\" ; rdfs:comment \"Test preview.\" ; \
         ga:scope <urn:test:scope> ; ga:profile <urn:test:profile> ; \
         ga:renderer ga:SpecificationPagesRenderer ; ga:documentType \
         ga:SpecificationDocument ; ga:slug \"finance\" ; ga:destination \
         \"again\" ; ga:publisher <urn:test:publisher> ; \
         ga:publicationStatus \"Draft\" ; ga:publicationDate \
         \"2026-01-01\"^^<http://www.w3.org/2001/XMLSchema#date> ; \
         ga:thisVersion <https://example.org/finance/again/> ; \
         ga:latestVersion <https://example.org/finance/again/> .\n",
    );
    std::fs::write(&definitions, body)?;
    let lenient = build(root.path(), &[]).await?;
    let stderr = String::from_utf8_lossy(&lenient.stderr);
    assert!(lenient.status.success(), "{stderr}");
    assert!(
        stderr.contains("duplicate-specification-route"),
        "{stderr}"
    );
    let site = root.path().join("output/site");
    assert!(site.join("specs/index.html").is_file());
    let report = std::fs::read_to_string(site.join("quality-issues.html"))?;
    assert!(report.contains("duplicate-specification-route"));
    let strict = build(root.path(), &["--strict"]).await?;
    assert!(
        !strict.status.success(),
        "an error fails --strict"
    );
    assert!(site.join("specs/index.html").is_file());
    Ok(())
}
