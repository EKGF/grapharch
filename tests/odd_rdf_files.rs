//! No RDF file ends a lenient build. What a file states in an unusual or
//! wrong way is shown as well as it can be, marked and reported with the name
//! of the file.
use {anyhow::Result, std::path::Path, tokio::process::Command};

const PREFIXES: &str = r#"
@prefix ex: <https://example.org/harbour#> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
@prefix vann: <http://purl.org/vocab/vann/> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
<https://example.org/harbour> a owl:Ontology ; rdfs:label "Harbour" .
ex:near a owl:ObjectProperty ; rdfs:label "near" .
"#;
/// No PDFs: these tests are about the website.
const OVERLAY: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                       .\n<urn:example:overlay> a ga:SiteOverlay ; \
                       ga:disableRenderer ga:TypstRenderer .\n";
const MARK: &str = "repeats the value it is part of";

struct Built {
    root:   tempfile::TempDir,
    /// The quality issues on standard error.
    issues: String,
}

impl Built {
    /// Build each of `files`, a name and what it states about its subject.
    async fn new(files: &[(&str, &str)]) -> Result<Self> {
        let (root, result) = Self::run("", files).await?;
        let issues = String::from_utf8_lossy(&result.stderr).into_owned();
        assert!(result.status.success(), "{issues}");
        Ok(Self { root, issues })
    }

    /// The same with more `definitions` in the site overlay, whatever comes
    /// of it.
    async fn run(
        definitions: &str,
        files: &[(&str, &str)],
    ) -> Result<(tempfile::TempDir, std::process::Output)> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        std::fs::create_dir_all(source.join(".grapharch"))?;
        std::fs::write(source.join("index.md"), "# Harbour\n")?;
        std::fs::write(
            source.join(".grapharch/project.ttl"),
            format!("{OVERLAY}{definitions}"),
        )?;
        for (name, statements) in files {
            std::fs::write(
                source.join(format!("{name}.ttl")),
                format!("{PREFIXES}{}", statements.replace("NAME", name)),
            )?;
        }
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--verbose"])
            .arg(&source)
            .arg("--output")
            .arg(root.path().join("output"))
            .output()
            .await?;
        Ok((root, result))
    }

    /// Whether an issue of the kind `code` names `file`.
    fn reports(&self, code: &str, file: &str) -> bool {
        self.issues
            .lines()
            .any(|line| line.contains(code) && line.contains(file))
    }

    /// The text of the pages that name `subject`, without the report.
    fn pages(&self, subject: &str) -> Result<String> {
        fn walk(at: &Path, found: &mut Vec<String>) -> Result<()> {
            for entry in std::fs::read_dir(at)? {
                let path = entry?.path();
                if path.is_dir() {
                    walk(&path, found)?;
                } else if path.extension().is_some_and(|e| e == "html") &&
                    !path.ends_with("quality-issues.html")
                {
                    found.push(std::fs::read_to_string(&path)?);
                }
            }
            Ok(())
        }
        let mut pages = Vec::new();
        walk(&self.root.path().join("output/site"), &mut pages)?;
        pages.retain(|page| page.contains(subject));
        Ok(pages.join("\n"))
    }
}

#[tokio::test]
async fn a_value_that_contains_itself_is_shown_once_and_marked() -> Result<()> {
    let built = Built::new(&[(
        "berth",
        r#"ex:berth a owl:Class ; rdfs:label "Berth" ; ex:near _:a .
               _:a rdfs:comment "the pilot station" ; ex:near _:b .
               _:b ex:near _:a ."#,
    )])
    .await?;
    assert!(
        built.reports("rdf-cyclic-value", "berth.ttl"),
        "{}",
        built.issues
    );
    let page = built.pages("the pilot station")?;
    assert!(page.contains(MARK));
    Ok(())
}

/// Each way in which blank nodes can lead back to themselves.
#[tokio::test]
async fn no_cycle_of_blank_nodes_ends_a_build() -> Result<()> {
    let files = [
        ("itself", "ex:near _:a . _:a ex:near _:a"),
        (
            "list",
            "ex:near _:a . _:a rdf:first 1 ; rdf:rest _:b . _:b rdf:first 2 ; \
             rdf:rest _:a",
        ),
        (
            "item",
            "ex:near _:a . _:a rdf:first _:a ; rdf:rest rdf:nil",
        ),
        (
            "restriction",
            "rdfs:subClassOf _:r . _:r a owl:Restriction ; owl:onProperty \
             ex:near ; owl:someValuesFrom _:r",
        ),
        (
            "union",
            "owl:equivalentClass _:u . _:u a owl:Class ; owl:unionOf _:l . \
             _:l rdf:first ex:near ; rdf:rest _:l",
        ),
        (
            "shape",
            "a sh:NodeShape ; sh:property _:p . _:p sh:path ex:near ; sh:node \
             _:n . _:n sh:property _:p",
        ),
        (
            "path",
            "a sh:NodeShape ; sh:property [ sh:path _:p ] . _:p \
             sh:inversePath _:p",
        ),
        ("kind", "a _:t . _:t a _:t"),
    ]
    .map(|(name, statements)| {
        (
            name,
            format!(
                "ex:NAME a owl:Class ; rdfs:label \"NAME\" ; {statements} ."
            ),
        )
    });
    let files: Vec<_> = files
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    let built = Built::new(&files).await?;
    for (name, _) in files {
        assert!(
            built.reports("rdf-cyclic-value", &format!("{name}.ttl")),
            "{name}: {}",
            built.issues
        );
    }
    Ok(())
}

#[tokio::test]
async fn malformed_lists_and_values_are_reported() -> Result<()> {
    let class = r#"ex:NAME a owl:Class ; rdfs:label "NAME" ; "#;
    let long = format!("rdfs:comment \"{}\"", "long ".repeat(400));
    let chain: String = (0..40)
        .map(|link| format!("_:n{link} ex:near _:n{} . ", link + 1))
        .collect();
    let cases = [
        (
            "unended",
            "ex:near [ rdf:first 1 ]",
            "rdf-malformed-list",
        ),
        (
            "twofirst",
            "ex:near [ rdf:first 1, 2 ; rdf:rest () ]",
            "rdf-malformed-list",
        ),
        (
            "textrest",
            r#"ex:near [ rdf:first 1 ; rdf:rest "end" ]"#,
            "rdf-malformed-list",
        ),
        (
            "lostcell",
            "ex:near [ rdf:first 1 ; rdf:rest ex:nowhere ]",
            "rdf-malformed-list",
        ),
        ("empty", "ex:near []", ""),
        (
            "undated",
            r#"dct:issued "someday"^^xsd:date"#,
            "rdf-unreadable-date",
        ),
        (
            "nested",
            r#"ex:near [ dct:issued "2026-02-31"^^xsd:date ]"#,
            "rdf-unreadable-date",
        ),
        (
            "titled",
            "rdfs:label ex:near",
            "rdf-value-not-text",
        ),
        (
            "query",
            "sh:sparql [ sh:select ex:near ; sh:message ex:near ]",
            "rdf-value-not-text",
        ),
        (
            "defined",
            "skos:definition ex:near ; skos:example ex:near",
            "",
        ),
        ("unlabelled", r#"rdfs:label "" "#, ""),
        ("long", long.as_str(), ""),
        ("literal", r#"rdfs:subClassOf "text", 5"#, ""),
    ];
    let mut files: Vec<_> = cases
        .iter()
        .map(|(name, statements, _)| (*name, format!("{class}{statements} .")))
        .collect();
    files.push(("deep", format!("{class}ex:near _:n0 . {chain}")));
    let files: Vec<_> = files
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    let built = Built::new(&files).await?;
    for (name, _, code) in cases {
        assert!(
            code.is_empty() || built.reports(code, &format!("{name}.ttl")),
            "{name}: {}",
            built.issues
        );
    }
    assert!(
        built.reports("rdf-subject-too-many-facts", "deep"),
        "{}",
        built.issues
    );
    Ok(())
}

#[tokio::test]
async fn unusable_namespace_declarations_are_reported() -> Result<()> {
    let built = Built::new(&[(
        "names",
        r#"<https://example.org/harbour>
            vann:preferredNamespacePrefix ex:near , "quayside" , "harbour" ;
            vann:preferredNamespaceUri "not an address" ;
            sh:declare [ sh:prefix "a b" ; sh:namespace "https://example.org/a#" ] ,
                [ sh:prefix "quay" ; sh:namespace "not an address" ] ,
                [ sh:prefix "crane" ; sh:namespace ex:near ] ."#,
    )])
    .await?;
    for refused in ["\"a b\"", "\"not an address\"", "a resource as"] {
        assert!(
            built.reports("invalid-namespace-declaration", refused),
            "{refused}: {}",
            built.issues
        );
    }
    Ok(())
}

/// The value that names the page of the ontology `harbour`.
fn slug(value: &str) -> String {
    format!(
        "<https://example.org/harbour> <https://ekgf.org/ontology/grapharch#slug> \
         {value} ."
    )
}

#[tokio::test]
async fn a_wrong_slug_outside_the_definitions_is_reported() -> Result<()> {
    for value in ["<urn:x>", "\"Not A Slug\"", "\"quay\", \"wharf\""] {
        let built = Built::new(&[("copied", &slug(value))]).await?;
        assert!(
            built.reports("unusable-grapharch-hint", "copied.ttl"),
            "{value}: {}",
            built.issues
        );
    }
    // A copied file that says it defines a website is one of them too.
    let copied = format!(
        "{} <urn:other:site> a <https://ekgf.org/ontology/grapharch#SiteOverlay> \
         ; <https://ekgf.org/ontology/grapharch#filePermalink> [] .",
        slug("5")
    );
    Built::new(&[("copied", &copied), ("berth", "ex:berth a owl:Class .")])
        .await?;
    // A usable one names the page.
    let built = Built::new(&[("copied", &slug("\"quay\""))]).await?;
    let page = "output/site/data/ontologies/quay/index.html";
    assert!(built.root.path().join(page).is_file());
    Ok(())
}

#[tokio::test]
async fn a_wrong_slug_in_the_definitions_ends_the_build() -> Result<()> {
    let result =
        Built::run(&slug("\"Not A Slug\""), &[("harbour", "")]).await?;
    assert!(!result.1.status.success());
    let error = String::from_utf8_lossy(&result.1.stderr);
    assert!(error.contains("invalid slug"), "{error}");
    // What the definitions say comes first, whatever another file says.
    let (root, output) = Built::run(&slug("\"quay\""), &[(
        "copied",
        &slug("\"Wrong One\""),
    )])
    .await?;
    let issues = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{issues}");
    assert!(
        !issues.contains("unusable-grapharch-hint"),
        "{issues}"
    );
    let page = "output/site/data/ontologies/quay/index.html";
    assert!(root.path().join(page).is_file());
    Ok(())
}
