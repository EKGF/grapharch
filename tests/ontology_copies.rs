//! GraphArch's ontology is part of the program. A copy of it in a repository
//! is passed over as if it did not exist, and what a repository states about
//! GraphArch's own terms never counts.
use {
    anyhow::{Result, ensure},
    grapharch_core::ontology::{FILES, IRI},
    regex::Regex,
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    },
    tokio::process::Command,
};

#[path = "support/family_repository.rs"]
#[allow(dead_code)]
mod family_repository;

const PREFIXES: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n\
     @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
     @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
     @prefix ex: <https://harbour.example/ns#> .\n";

/// A repository about a harbour, whose home page links to a file.
struct Harbour {
    root:   tempfile::TempDir,
    source: PathBuf,
}

impl Harbour {
    fn new() -> Result<Self> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("harbour");
        std::fs::create_dir_all(source.join("ontology"))?;
        let harbour = Self { root, source };
        harbour.write(
            "README.md",
            "# Harbour\n\nBuilt on [an ontology](ontology/publication.ttl).\n",
        )?;
        harbour.statements(
            "berths.ttl",
            "ex: a owl:Ontology ; rdfs:label \"Harbour\"@en .\nex:Berth a \
             owl:Class ; rdfs:label \"Berth\"@en ; rdfs:isDefinedBy ex: .",
        )?;
        Ok(harbour)
    }

    fn write(&self, path: &str, text: &str) -> Result<()> {
        Ok(std::fs::write(self.source.join(path), text)?)
    }

    fn statements(&self, path: &str, statements: &str) -> Result<()> {
        self.write(path, &format!("{PREFIXES}{statements}\n"))
    }

    async fn run(
        &self,
        output: &str,
    ) -> Result<(PathBuf, std::process::Output)> {
        let output = self.root.path().join(output);
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--output"])
            .arg(&output)
            .arg(&self.source)
            .output()
            .await?;
        Ok((output, result))
    }

    /// Publish the website that `site.ttl` defines.
    async fn publish(&self, output: &str) -> Result<std::process::Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["publication", "build-site", "--source"])
            .arg(&self.source)
            .arg("--definitions")
            .arg(self.source.join("site.ttl"))
            .args(["--project", "urn:harbour"])
            .args(["--target", "urn:harbour:site", "--output-root"])
            .arg(self.root.path().join(output))
            .output()
            .await?)
    }

    /// The pages of the built website, without the identities of the build.
    async fn pages(&self, output: &str) -> Result<BTreeMap<String, String>> {
        let (output, result) = self.run(output).await?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        pages(&output.join("site"))
    }
}

fn pages(site: &Path) -> Result<BTreeMap<String, String>> {
    let identity = Regex::new("[0-9a-f]{40,}")?;
    let mut pages = BTreeMap::new();
    let mut directories = vec![site.to_owned()];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory)? {
            let path = entry?.path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            let text = if path.extension().is_some_and(|kind| kind == "html") {
                let page = std::fs::read_to_string(&path)?;
                identity.replace_all(&page, "#").into_owned()
            } else {
                String::new()
            };
            let name = grapharch_core::page::source_path(site, &path)?;
            pages.insert(name, text);
        }
    }
    Ok(pages)
}

fn assert_same(
    expected: &BTreeMap<String, String>,
    found: &BTreeMap<String, String>,
) {
    assert_eq!(
        expected.keys().collect::<Vec<_>>(),
        found.keys().collect::<Vec<_>>()
    );
    for (name, page) in expected {
        assert!(page == &found[name], "{name} differs");
    }
}

#[tokio::test]
async fn copies_of_the_ontology_leave_no_trace() -> Result<()> {
    let harbour = Harbour::new()?;
    let without = harbour.pages("without").await?;
    assert!(without.contains_key("index.html"));

    for file in FILES {
        harbour.write(&format!("ontology/{}", file.name()), file.text())?;
    }
    assert_same(&without, &harbour.pages("full").await?);

    // An older copy has a term that is gone; a changed one gives a chapter
    // a second name.
    for (name, addition) in [
        (
            "publication.ttl",
            format!("<{IRI}#Gone> a owl:Class ; rdfs:isDefinedBy <{IRI}> ."),
        ),
        (
            "chapters.ttl",
            "ga:ProjectChapter rdfs:label \"Ours\"@en .".to_owned(),
        ),
    ] {
        let path = format!("ontology/{name}");
        let text = std::fs::read_to_string(harbour.source.join(&path))?;
        harbour.write(&path, &format!("{text}\n{addition}\n"))?;
    }
    assert_same(&without, &harbour.pages("changed").await?);
    Ok(())
}

#[tokio::test]
async fn statements_about_built_in_terms_change_nothing() -> Result<()> {
    let harbour = Harbour::new()?;
    let added = format!("{IRI}#{}", "Quay");
    harbour.statements(
        "extensions.ttl",
        &format!(
            "ex:Quay a owl:Class ; rdfs:label \"Quay\"@en \
             .\nga:ProjectChapter rdfs:label \"Our chapter\"@en ; ga:route \
             \"ours\" .\nga:Project rdfs:subClassOf ex:Quay .\n<{added}> a \
             owl:Class ; rdfs:label \"Added class\"@en ."
        ),
    )?;
    let pages = harbour.pages("output").await?;
    assert!(!pages.keys().any(|name| name.starts_with("ours/")));
    let home = &pages["index.html"];
    assert!(!home.contains("Our chapter"), "{home}");
    let issues = &pages["quality-issues.html"];
    for expected in [
        "redefined-grapharch-term",
        "https://ekgf.org/ontology/grapharch#ProjectChapter",
        "unknown-grapharch-term",
        &added,
    ] {
        assert!(issues.contains(expected), "{expected}: {issues}");
    }
    assert!(!issues.contains("Added class"));
    Ok(())
}

/// A link to a missing file is reported with the file that may be meant. That
/// is never a copy, the one that the link names no more than another.
#[tokio::test]
async fn a_copy_is_not_suggested_for_a_missing_file() -> Result<()> {
    let harbour = Harbour::new()?;
    harbour.write(
        "README.md",
        "# Harbour\n\nBuilt on [an ontology](ontology/publication.ttl) and \
         [an older one](old/publication.ttl). See [the \
         berths](old/berths.ttl).\n",
    )?;
    let copy = FILES
        .into_iter()
        .find(|file| file.name() == "publication.ttl")
        .expect("the ontology declares itself");
    harbour.write("ontology/publication.ttl", copy.text())?;
    for arguments in [&["init", "-q", "-b", "main"][..], &["add", "."], &[
        "commit",
        "-q",
        "-m",
        "Add the harbour",
    ]] {
        family_repository::git(&harbour.source, arguments)?;
    }
    let pages = harbour.pages("output").await?;
    let issues = &pages["quality-issues.html"];
    for file in ["ontology/publication.ttl", "old/publication.ttl"] {
        assert!(
            issues.contains(&format!("{file} does not exist")),
            "{file}: {issues}"
        );
    }
    assert!(issues.contains("but berths.ttl does"), "{issues}");
    assert!(
        !issues.contains("but ontology/publication.ttl does"),
        "{issues}"
    );
    Ok(())
}

/// A specification made from a copy fails as one made from no file, and the
/// message says how to publish GraphArch's own ontology.
#[tokio::test]
async fn a_copy_named_as_an_ontology_source_is_a_missing_file() -> Result<()> {
    let harbour = Harbour::new()?;
    harbour.statements(
        "site.ttl",
        "@prefix dct: <http://purl.org/dc/terms/> .\n<urn:harbour> a \
         ga:Project ; dct:title \"Harbour\" ; ga:target <urn:harbour:site> , \
         <urn:harbour:spec> .\n<urn:harbour:scope> a ga:Scope \
         .\n<urn:harbour:profile> a ga:Profile .\n<urn:harbour:site> a \
         ga:Target ; dct:title \"Harbour\" ; ga:renderer ga:WebsiteRenderer ; \
         ga:scope <urn:harbour:scope> ; ga:profile <urn:harbour:profile> ; \
         ga:destination \"site\" .\n<urn:harbour:spec> a ga:Target ; \
         dct:title \"Specification\" ; ga:renderer ga:SpecificationRenderer ; \
         ga:documentType ga:SpecificationDocument ; ga:slug \"spec\" ; \
         ga:scope <urn:harbour:scope> ; ga:profile <urn:harbour:profile> ; \
         ga:ontologySource \"ontology/publication.ttl\" ; ga:destination \
         \"spec\" .",
    )?;
    let missing = harbour.publish("missing").await?;
    let copy = FILES
        .into_iter()
        .find(|file| file.name() == "publication.ttl")
        .expect("the ontology declares itself");
    harbour.write("ontology/publication.ttl", copy.text())?;
    let copied = harbour.publish("copied").await?;
    let message = String::from_utf8_lossy(&copied.stderr);
    assert_eq!(
        missing.status.code(),
        copied.status.code(),
        "{}\n{message}",
        String::from_utf8_lossy(&missing.stderr)
    );
    assert!(
        message.contains("a copy of GraphArch's own ontology"),
        "{message}"
    );
    Ok(())
}
