//! A build into the folder of an earlier build of the same project replaces
//! everything that build wrote, and nothing that GraphArch did not write.
use {
    crate::harbour,
    anyhow::{Result, ensure},
    std::{
        collections::BTreeMap,
        fs,
        path::{Path, PathBuf},
        process::{Command, Output},
    },
};

/// A website that contains the family specification and its PDF. Unlike the
/// targets of `harbour`, which the build finds in `grapharch.ttl` and
/// publishes one by one, those of this repository become part of the website
/// that the build makes of the whole repository.
const CONTAINED: &str = r#"
<urn:test:project> ga:target <urn:test:site>, <urn:test:pdf> .
<urn:test:site> a ga:Target ; dct:title "Finance" ; ga:scope <urn:test:site-scope> ;
    ga:profile <urn:test:site-profile> ; ga:renderer ga:WebsiteRenderer ; ga:destination "site" ;
    ga:containsTarget <urn:test:specification>, <urn:test:pdf> .
<urn:test:site-scope> a ga:Scope .
<urn:test:site-profile> a ga:Profile .
<urn:test:pdf> a ga:Target ; dct:title "Finance reference" ;
    dct:description "The finance ontology specification." ; rdfs:comment "Test preview." ;
    ga:scope <urn:test:scope> ; ga:profile <urn:test:pdf-profile> ;
    ga:renderer ga:TypstRenderer ; ga:documentType ga:SpecificationDocument ;
    ga:slug "finance" ; ga:destination "site/pdf" ;
    ga:publisher <urn:test:publisher> ; ga:publicationStatus "Draft" ;
    ga:publicationDate "2026-01-01"^^<http://www.w3.org/2001/XMLSchema#date> ;
    ga:thisVersion <https://example.org/finance/pdf/> ;
    ga:latestVersion <https://example.org/finance/pdf/> .
<urn:test:pdf-profile> a ga:Profile ; artpub:publishesFamily <urn:test:family> ;
    ga:theme ga:SpecificationTheme .
"#;
/// Its PDF.
const CONTAINED_PDF: &str = "site/pdf/example-spec-finance.pdf";

struct Project {
    root: tempfile::TempDir,
}

impl Project {
    fn harbour(definitions: &str) -> Result<Self> {
        let project = Self { root: tempfile::tempdir()? };
        harbour::write(&project.source(), definitions)?;
        project.committed()
    }

    fn finance() -> Result<Self> {
        let project = Self { root: tempfile::tempdir()? };
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/chapters/specs-family"),
            &project.source(),
        )?;
        let definitions = project.source().join("docs/publishing/family.ttl");
        let text = fs::read_to_string(&definitions)?;
        let (from, to) = ("\"specification\"", "\"site/spec/main\"");
        assert!(text.contains(from));
        fs::write(definitions, text.replace(from, to) + CONTAINED)?;
        project.committed()
    }

    fn committed(self) -> Result<Self> {
        self.git(&["init", "-q", "-b", "main"])?;
        self.commit()?;
        Ok(self)
    }

    fn git(&self, arguments: &[&str]) -> Result<()> {
        let status = Command::new("git")
            .args(["-c", "user.name=Test"])
            .args(["-c", "user.email=test@example.org"])
            .args(["-c", "commit.gpgsign=false"])
            .args(arguments)
            .current_dir(self.source())
            .status()?;
        ensure!(status.success(), "git {arguments:?}");
        Ok(())
    }

    /// Some specifications are built from what is committed.
    fn commit(&self) -> Result<()> {
        self.git(&["add", "."])?;
        self.git(&["commit", "-q", "-m", "Describe"])
    }

    fn source(&self) -> PathBuf { self.root.path().join("source") }

    fn output(&self, name: &str) -> PathBuf { self.root.path().join(name) }

    fn run(&self, output: &str) -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--output"])
            .arg(self.output(output))
            .arg(self.source())
            .output()?)
    }

    /// The files of a build into the folder `output`, by path. The request
    /// of a build, which is hidden, has the random name of its job.
    fn build(&self, output: &str) -> Result<BTreeMap<String, Vec<u8>>> {
        let result = self.run(output)?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let root = self.output(output);
        let mut files = BTreeMap::new();
        read(&root, &root, &mut files)?;
        Ok(files)
    }

    /// Replace the text `from` of the source `file` by `to`.
    fn change(&self, file: &str, from: &str, to: &str) -> Result<()> {
        let path = self.source().join(file);
        let text = fs::read_to_string(&path)?;
        assert!(text.contains(from), "{file}: {text}");
        fs::write(path, text.replace(from, to))?;
        self.commit()
    }
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn read(
    root: &Path,
    folder: &Path,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            read(root, &path, files)?;
        } else {
            let name = path
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            if !name.contains(".grapharch-") {
                files.insert(name, fs::read(path)?);
            }
        }
    }
    Ok(())
}

/// The names of the files that differ.
fn differences(
    one: &BTreeMap<String, Vec<u8>>,
    other: &BTreeMap<String, Vec<u8>>,
) -> Vec<String> {
    one.keys()
        .chain(other.keys())
        .filter(|name| one.get(*name) != other.get(*name))
        .cloned()
        .collect()
}

/// `project`, whose PDF at `pdf` shows the text that `change` replaces.
fn is_replaced(project: &Project, pdf: &str, change: [&str; 3]) -> Result<()> {
    let first = project.build("output")?;
    assert!(first.contains_key(pdf), "{:?}", first.keys());
    assert_eq!(
        differences(&first, &project.build("output")?),
        Vec::<String>::new(),
        "the same sources"
    );
    let [file, from, to] = change;
    project.change(file, from, to)?;
    let changed = project.build("output")?;
    assert_ne!(first.get(pdf), changed.get(pdf), "{pdf}");
    assert_eq!(
        differences(&project.build("fresh")?, &changed),
        Vec::<String>::new(),
        "as in a new folder"
    );
    Ok(())
}

#[test]
fn a_website_with_specifications_as_a_part_is_replaced() -> Result<()> {
    is_replaced(&Project::finance()?, CONTAINED_PDF, [
        "ontologies/finance.ttl",
        "\"Account\"",
        "\"Ledger\"",
    ])
}

/// The website lists them no more, so they would stay forever.
#[test]
fn targets_that_leave_the_website_leave_the_output() -> Result<()> {
    let project = Project::finance()?;
    project.build("output")?;
    project.change(
        "docs/publishing/family.ttl",
        "<urn:test:specification>, <urn:test:pdf>",
        "<urn:test:specification>",
    )?;
    project.change(
        "docs/publishing/family.ttl",
        "<urn:test:site>, <urn:test:pdf>",
        "<urn:test:site>",
    )?;
    let changed = project.build("output")?;
    assert!(
        !changed.contains_key(CONTAINED_PDF),
        "{:?}",
        changed.keys()
    );
    assert!(changed.contains_key("site/spec/main/index.html"));
    Ok(())
}

#[test]
fn targets_with_a_publication_each_are_replaced() -> Result<()> {
    let quay = ["family.ttl", "\"Quay\"@en", "\"Jetty\"@en"];
    is_replaced(
        &Project::harbour(&harbour::contained())?,
        "site/pdf/example-spec-pdf.pdf",
        quay,
    )?;
    is_replaced(
        &Project::harbour(&harbour::separate())?,
        "pdf/example-spec-pdf.pdf",
        quay,
    )
}

#[test]
fn a_specification_of_an_ontology_file_is_replaced() -> Result<()> {
    is_replaced(
        &Project::harbour(&harbour::hosted())?,
        "site/spec/develop/example-spec-vocabulary.pdf",
        ["vocabulary.ttl", "\"Berth\"@en", "\"Mooring\"@en"],
    )
}

/// Not even one with the name of a file that the build would write.
#[test]
fn a_file_of_someone_else_is_never_replaced() -> Result<()> {
    let project = Project::finance()?;
    let mine = project.output("before").join(CONTAINED_PDF);
    fs::create_dir_all(mine.parent().expect("a folder"))?;
    fs::write(&mine, "mine")?;
    assert!(!project.run("before")?.status.success());
    assert_eq!(fs::read_to_string(&mine)?, "mine");

    project.build("after")?;
    let mine = project.output("after").join("site/pdf/mine.pdf");
    fs::write(&mine, "mine")?;
    let result = project.run("after")?;
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success(), "the file is in the way");
    assert!(error.contains("mine.pdf"), "{error}");
    assert_eq!(fs::read_to_string(&mine)?, "mine");
    Ok(())
}
