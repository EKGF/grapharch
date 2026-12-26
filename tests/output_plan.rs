//! `grapharch build` records which outputs it publishes, where and why, and
//! writes exactly those.
#[path = "support/harbour.rs"]
mod harbour;
#[path = "support/output_plan.rs"]
mod output_plan;

use {
    anyhow::{Result, ensure},
    output_plan::{Planned, planned, written},
    std::{collections::BTreeMap, path::Path, process::Command},
};

/// A repository and what a build of it publishes.
struct Repository {
    root: tempfile::TempDir,
}

/// The kind, path and origin of one output.
type Expected<'a> = (&'a str, &'a str, bool);

const INFERRED: bool = true;
const DECLARED: bool = false;

impl Repository {
    fn new(files: &[(&str, &str)]) -> Result<Self> {
        let repository = Self { root: tempfile::tempdir()? };
        std::fs::create_dir(repository.source())?;
        for (path, text) in files {
            let path = repository.source().join(path);
            std::fs::create_dir_all(path.parent().expect("a directory"))?;
            std::fs::write(path, text)?;
        }
        Ok(repository)
    }

    /// A repository of `tests/fixtures/chapters`, with more `files`.
    fn fixture(name: &str, files: &[(&str, &str)]) -> Result<Self> {
        let repository = Self::new(files)?;
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/chapters")
                .join(name),
            &repository.source(),
        )?;
        Ok(repository)
    }

    fn harbour(definitions: &str) -> Result<Self> {
        let repository = Self::new(&[])?;
        harbour::write(&repository.source(), definitions)?;
        Ok(repository)
    }

    fn source(&self) -> std::path::PathBuf { self.root.path().join("source") }

    /// Commit everything, so that ontologies without a date have one.
    fn committed(self) -> Result<Self> {
        for arguments in [&["init", "-q", "-b", "main"][..], &["add", "."], &[
            "commit", "-q", "-m", "Add",
        ]] {
            let status = Command::new("git")
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=t@example.org",
                ])
                .args(["-c", "commit.gpgsign=false"])
                .args(arguments)
                .current_dir(self.source())
                .status()?;
            ensure!(status.success(), "git {arguments:?}");
        }
        Ok(self)
    }

    fn output(&self) -> std::path::PathBuf { self.root.path().join("output") }

    fn run(&self) -> Result<std::process::Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(self.source())
            .arg("--output")
            .arg(self.output())
            .output()?)
    }

    fn build(&self) -> Result<BTreeMap<String, Planned>> {
        let result = self.run()?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        self.compared()
    }

    /// The plan, which must name what the build wrote, all of it at the
    /// address it wanted.
    fn compared(&self) -> Result<BTreeMap<String, Planned>> {
        let plan = self.written_as_planned()?;
        for (iri, planned) in &plan {
            assert_eq!(iri, planned.path(), "nothing moved");
        }
        Ok(plan)
    }

    /// The plan, which must name what the build wrote.
    fn written_as_planned(&self) -> Result<BTreeMap<String, Planned>> {
        let output = self.output();
        let plan = planned(&output)?;
        let addresses = plan
            .values()
            .filter(|output| output.kind() != "RdfOutput")
            .map(|output| output.path().to_owned())
            .collect();
        assert_eq!(
            written(&output)?,
            addresses,
            "written, then planned"
        );
        for planned in plan.values() {
            assert!(
                output.join(planned.path()).exists(),
                "{}",
                planned.path()
            );
        }
        Ok(plan)
    }

    fn publishes(&self, expected: &[Expected<'_>]) -> Result<()> {
        let plan = self.build()?;
        let mut found: Vec<_> = plan
            .values()
            .map(|output| (output.path(), output.kind(), output.inferred()))
            .collect();
        found.sort_unstable();
        let mut expected: Vec<_> = expected
            .iter()
            .map(|(kind, path, inferred)| (*path, *kind, *inferred))
            .collect();
        expected.sort_unstable();
        assert_eq!(found, expected);
        Ok(())
    }
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

const NO_PDF: (&str, &str) = (
    ".grapharch/project.ttl",
    "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n<urn:overlay> a \
     ga:SiteOverlay ; ga:disableRenderer ga:TypstRenderer .\n",
);

#[test]
fn pages_are_one_website_with_a_pdf() -> Result<()> {
    let repository = Repository::new(&[
        ("README.md", "# Harbour guide\n\nWelcome.\n"),
        ("docs/quay.md", "# Quay\n\nMoor here.\n"),
    ])?;
    repository.publishes(&[
        ("WebsiteOutput", "site/", INFERRED),
        ("PdfOutput", "site/harbour-guide.pdf", INFERRED),
    ])
}

#[test]
fn a_pdf_is_planned_where_a_page_leaves_room_for_it() -> Result<()> {
    let repository = Repository::new(&[
        ("README.md", "# Harbour guide\n\nWelcome.\n"),
        ("harbour-guide.pdf.md", "# About the PDF\n"),
    ])?;
    let result = repository.run()?;
    let message = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{message}");
    let plan = repository.written_as_planned()?;
    let moved: Vec<_> = plan
        .iter()
        .filter(|(iri, output)| *iri != output.path())
        .map(|(iri, output)| (iri.as_str(), output.path()))
        .collect();
    assert_eq!(moved, [(
        "site/harbour-guide.pdf",
        "site/harbour-guide-2.pdf"
    )]);
    Ok(())
}

/// The addresses of the PDFs of a website for software with a version.
fn released_harbour(
    more: &[(&str, &str)],
) -> Result<(Repository, Vec<String>)> {
    let mut files = vec![
        ("README.md", "# Harbour\n\nWelcome.\n"),
        (
            "Cargo.toml",
            "[package]\nname = \"harbour\"\nversion = \"1.2.3\"\nedition = \
             \"2024\"\n",
        ),
        (
            "src/lib.rs",
            "//! Berths.\n\n/// A berth.\npub struct Berth;\n",
        ),
    ];
    files.extend_from_slice(more);
    let repository = Repository::new(&files)?;
    let plan = repository.build()?;
    let pdfs = plan
        .values()
        .filter(|output| output.kind() == "PdfOutput")
        .map(|output| output.path().to_owned())
        .collect();
    Ok((repository, pdfs))
}

#[test]
fn a_pdf_with_a_version_in_its_name_has_a_copy_without_it() -> Result<()> {
    let (repository, pdfs) = released_harbour(&[])?;
    assert_eq!(pdfs, [
        "site/harbour-1.2.3.pdf",
        "site/harbour.pdf"
    ]);
    let read = |path: &str| std::fs::read(repository.output().join(path));
    assert!(read("site/harbour.pdf")? == read("site/harbour-1.2.3.pdf")?);
    let manifest = String::from_utf8(read("site/manifest.yaml")?)?;
    for pdf in ["harbour-1.2.3.pdf", "harbour.pdf"] {
        assert_eq!(
            manifest.matches(&format!("- {pdf}\n")).count(),
            1,
            "{manifest}"
        );
    }
    let home = String::from_utf8(read("site/index.html")?)?;
    assert!(home.contains("harbour-1.2.3.pdf"));
    assert!(
        !home.contains("harbour.pdf"),
        "one link to one PDF"
    );
    Ok(())
}

#[test]
fn a_page_keeps_the_address_of_the_copy_of_the_pdf() -> Result<()> {
    let (repository, pdfs) =
        released_harbour(&[("harbour.pdf.md", "# About the PDF\n")])?;
    assert_eq!(pdfs, ["site/harbour-1.2.3.pdf"]);
    let page = repository.output().join("site/harbour.pdf/index.html");
    assert!(std::fs::read_to_string(page)?.contains("About the PDF"));
    Ok(())
}

#[test]
fn ontologies_have_specifications_and_grouped_pdfs() -> Result<()> {
    let plan = Repository::fixture("pdf-granularity", &[])?
        .committed()?
        .build()?;
    let count = |kind: &str| {
        plan.values().filter(|output| output.kind() == kind).count()
    };
    // Three FIBO ontologies share one PDF; the harbour ontology has its own,
    // and so has the website.
    assert_eq!(
        (count("SpecificationOutput"), count("PdfOutput")),
        (4, 3),
        "{plan:?}"
    );
    assert!(plan["site/pdf/fibo.pdf"].inferred());
    let harbour = &plan["site/spec/harbour/"];
    assert_eq!(
        harbour.subject(),
        plan["site/pdf/harbour.pdf"].subject()
    );
    assert!(harbour.subject().is_some());
    Ok(())
}

#[test]
fn a_site_without_pdfs_plans_none() -> Result<()> {
    let plan = Repository::fixture("ontologies", &[NO_PDF])?
        .committed()?
        .build()?;
    assert!(
        plan.contains_key("site/spec/harbour/"),
        "{plan:?}"
    );
    assert!(
        plan.values().all(|output| output.kind() != "PdfOutput"),
        "{plan:?}"
    );
    Ok(())
}

#[test]
fn colliding_ontology_slugs_have_an_output_each() -> Result<()> {
    Repository::fixture("slug-collisions", &[])?
        .committed()?
        .build()?;
    Ok(())
}

#[test]
fn definitions_add_declared_specifications() -> Result<()> {
    let plan = Repository::fixture("specs-single", &[])?.build()?;
    assert!(!plan["site/spec/finance/"].inferred());
    assert!(plan["site/pdf/finance.pdf"].inferred());
    assert!(plan["site/"].inferred());
    Repository::fixture("specs-family", &[])?.build()?;
    Ok(())
}

/// One of two files with an address is published, and a page that GraphArch
/// makes moves away from a file. Neither moves an output.
#[test]
fn pages_with_the_same_address_leave_the_plan_as_it_is() -> Result<()> {
    let plan = Repository::fixture("ontologies", &[
        ("index.md", "# Harbour website\n"),
        ("data/index.md", "# Written data\n"),
        ("data/ontologies/index.md", "# Written models\n"),
    ])?
    .committed()?
    .build()?;
    assert!(
        plan.contains_key("site/spec/harbour/"),
        "{plan:?}"
    );
    Ok(())
}

#[test]
fn an_imported_site_is_one_website() -> Result<()> {
    let mkdocs = Repository::new(&[
        ("mkdocs.yml", "site_name: Orchard handbook\n"),
        ("docs/index.md", "# Orchard\n\nWelcome.\n"),
    ])?;
    mkdocs.publishes(&[
        ("WebsiteOutput", "site/", INFERRED),
        ("PdfOutput", "site/orchard-handbook.pdf", INFERRED),
    ])?;
    let mdbook = Repository::new(&[
        ("book.toml", "[book]\ntitle = \"Orchard Book\"\n"),
        (
            "src/SUMMARY.md",
            "# Summary\n\n- [Planting](./planting.md)\n",
        ),
        ("src/planting.md", "# Planting\n\nDig.\n"),
    ])?;
    mdbook.publishes(&[
        ("WebsiteOutput", "site/", INFERRED),
        ("PdfOutput", "site/orchard-book.pdf", INFERRED),
    ])
}

#[test]
fn declared_targets_are_published_where_they_say() -> Result<()> {
    Repository::harbour(&harbour::contained())?.publishes(&[
        ("WebsiteOutput", "site/", DECLARED),
        ("PdfOutput", "site/harbour.pdf", INFERRED),
        ("FamilyOutput", "site/spec/main/", DECLARED),
        (
            "PdfOutput",
            "site/pdf/example-spec-pdf.pdf",
            DECLARED,
        ),
        ("RdfOutput", "site/rdf/harbour.ttl", DECLARED),
    ])
}

#[test]
fn a_website_hosts_the_specification_of_an_ontology_file() -> Result<()> {
    let plan = Repository::harbour(&harbour::hosted())?.build()?;
    let specification = &plan["site/spec/develop/"];
    assert_eq!(specification.kind(), "SpecificationOutput");
    assert!(!specification.inferred());
    assert_eq!(
        specification.subject(),
        Some("https://example.org/berth")
    );
    assert!(plan["site/spec/develop/example-spec-vocabulary.pdf"].inferred());
    Ok(())
}

/// The files of `<urn:example:lost>` are the text of a source that nothing
/// collects, which only rendering reports.
#[test]
fn a_target_that_cannot_be_planned_does_not_stop_the_others() -> Result<()> {
    let repository = Repository::harbour(&format!(
        "{}\n<urn:example:project> ga:target <urn:example:lost> \
         .\n<urn:example:lost> a ga:Target ; dct:title \"Lost\" ; ga:renderer \
         ga:RdfRenderer ; ga:slug \"lost\" ; ga:destination \"lost\" ; \
         ga:rdfSource <urn:example:uncollected> ; ga:rdfFormat \
         ga:SourceTextFormat .\n<urn:example:uncollected> a ga:CollectorUse ; \
         ga:collectorType ga:RdfFileCollector ; ga:source \"family.ttl\" .\n",
        harbour::separate()
    ))?;
    let result = repository.run()?;
    let message = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success(), "{message}");
    assert!(
        message.contains("1 of 5 targets could not be built"),
        "{message}"
    );
    let plan = repository.compared()?;
    assert!(plan.contains_key("rdf/harbour.ttl"), "{plan:?}");
    assert!(plan.contains_key("website/"), "{plan:?}");
    Ok(())
}
