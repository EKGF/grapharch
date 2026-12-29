//! The downloads of an ontology that uses annotation properties
//! without declaring them: the OWL 2 formats declare them, the original and
//! the RDF formats don't change, and what no declaration can solve is one
//! quality issue.
use {
    anyhow::Result,
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const PREFIXES: &str = "\
    @prefix dct: <http://purl.org/dc/terms/> .\n\
    @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
    @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
    @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
    @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n\
    @prefix kite: <https://example.org/kite#> .\n";

const OWL_EXTENSIONS: [&str; 5] = ["ofn", "omn", "owx", "owj", "owjl"];

struct Built {
    root:    tempfile::TempDir,
    issues:  Vec<String>,
    guesses: Vec<String>,
}

impl Built {
    /// Build the website of one ontology, `kite.ttl`.
    async fn of(ontology: &str) -> Result<Self> {
        let root = tempfile::tempdir()?;
        tokio::fs::write(
            root.path().join("kite.ttl"),
            format!("{PREFIXES}{ontology}"),
        )
        .await?;
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--verbose"])
            .current_dir(root.path())
            .output()
            .await?;
        let report = String::from_utf8(result.stderr)?;
        assert!(result.status.success(), "{report}");
        let [issues, guesses] = [
            "ontology-format-skipped",
            "undeclared-property-read-as-annotation",
        ]
        .map(|code| {
            report
                .lines()
                .filter(|line| line.contains(code))
                .map(str::to_owned)
                .collect()
        });
        Ok(Self { root, issues, guesses })
    }

    /// The directory of the ontology's page, and the page.
    async fn page(&self) -> Result<(PathBuf, String)> {
        let mut pending = vec![self.root.path().join(".grapharch/output/site")];
        while let Some(directory) = pending.pop() {
            let mut entries = tokio::fs::read_dir(&directory).await?;
            while let Some(entry) = entries.next_entry().await? {
                if entry.file_type().await?.is_dir() {
                    pending.push(entry.path());
                } else if entry.file_name() == "index.html" {
                    let html = tokio::fs::read_to_string(entry.path()).await?;
                    if html.contains("ontology-downloads") {
                        return Ok((directory, html));
                    }
                }
            }
        }
        anyhow::bail!("no page has downloads")
    }
}

async fn read(directory: &Path, extension: &str) -> Result<String> {
    Ok(
        tokio::fs::read_to_string(directory.join(format!("kite.{extension}")))
            .await?,
    )
}

#[tokio::test]
async fn the_owl_formats_declare_known_annotation_properties() -> Result<()> {
    let built = Built::of(
        "<https://example.org/kite> a owl:Ontology ;\n\
         dct:license <https://example.org/licence> ;\n\
         dct:issued \"2026-01-02\"^^xsd:date ;\n\
         sh:declare [ sh:prefix \"kite\" ;\n\
         sh:namespace \"https://example.org/kite#\"^^xsd:anyURI ] .\n\
         kite:Kite a owl:Class ; rdfs:label \"Kite\"@en ;\n\
         skos:definition \"A toy that flies on a string.\"@en .\n",
    )
    .await?;
    assert_eq!(built.issues, Vec::<String>::new());
    assert_eq!(built.guesses, Vec::<String>::new());
    let (directory, html) = built.page().await?;
    for extension in OWL_EXTENSIONS {
        let text = read(&directory, extension).await?;
        for name in ["license", "issued", "declare", "prefix", "definition"] {
            assert!(
                text.contains(name),
                "{extension} has no {name}: {text}"
            );
        }
    }
    let functional = read(&directory, "ofn").await?;
    assert_eq!(
        functional
            .matches("Declaration(AnnotationProperty(")
            .count(),
        6,
        "{functional}"
    );
    // The original and the RDF formats say what the source says.
    assert_eq!(
        read(&directory, "ttl").await?,
        tokio::fs::read_to_string(built.root.path().join("kite.ttl")).await?
    );
    assert!(!read(&directory, "nt").await?.contains("AnnotationProperty"));
    // The page states the difference.
    assert!(html.contains("without declaring"), "{html}");
    assert!(
        html.contains("<code>dcterms:license</code>"),
        "{html}"
    );
    assert!(
        html.contains("<code>skos:definition</code>"),
        "{html}"
    );
    Ok(())
}

#[tokio::test]
async fn a_property_used_only_on_individuals_stays_undeclared() -> Result<()> {
    let built = Built::of(
        "<https://example.org/kite> a owl:Ontology .\n\
         kite:Kite a owl:Class ; rdfs:label \"Kite\"@en .\n\
         kite:red a owl:NamedIndividual , kite:Kite ;\n\
         dct:creator <https://example.org/maker> .\n",
    )
    .await?;
    let [issue] = built.issues.as_slice() else {
        panic!("{:?}", built.issues)
    };
    assert!(
        issue.contains("http://purl.org/dc/terms/creator"),
        "{issue}"
    );
    let (directory, html) = built.page().await?;
    assert!(!directory.join("kite.ofn").exists());
    assert!(!html.contains("without declaring"));
    Ok(())
}

#[tokio::test]
async fn a_property_nothing_declares_is_declared_and_reported() -> Result<()> {
    let built = Built::of(
        "<https://example.org/kite> a owl:Ontology ; kite:status \"Draft\" .\n\
         kite:Kite a owl:Class ; rdfs:label \"Kite\"@en ;\n\
         dct:creator <https://example.org/maker> ; kite:tail \"long\" .\n",
    )
    .await?;
    assert_eq!(built.issues, Vec::<String>::new());
    let [guess] = built.guesses.as_slice() else {
        panic!("{:?}", built.guesses)
    };
    for name in ["status", "tail"] {
        assert!(guess.contains(&format!("https://example.org/kite#{name}")));
    }
    // Dublin Core is well known, so that is no guess.
    assert!(!guess.contains("creator"), "{guess}");
    let (directory, html) = built.page().await?;
    for extension in OWL_EXTENSIONS {
        assert!(read(&directory, extension).await?.contains("tail"));
    }
    assert!(html.contains("without declaring"), "{html}");
    Ok(())
}

#[tokio::test]
async fn one_issue_names_the_formats_and_the_undeclared_terms() -> Result<()> {
    let built = Built::of(
        "<https://example.org/kite> a owl:Ontology ;\n\
         dct:license <https://example.org/licence> .\n\
         kite:Kite a owl:Class ; rdfs:label \"Kite\"@en ;\n\
         kite:tail \"long\" ; kite:string \"short\" .\n\
         kite:tail rdfs:domain kite:Kite . kite:string rdfs:domain kite:Kite .\n",
    )
    .await?;
    let [issue] = built.issues.as_slice() else {
        panic!("{:?}", built.issues)
    };
    for part in [
        "OWL Functional Syntax",
        "OWL Manchester Syntax",
        "OWL/XML",
        "OWL/JSON",
        "OWL/JSON Lines",
        "https://example.org/kite#tail",
        "https://example.org/kite#string",
    ] {
        assert!(issue.contains(part), "{part} is not in {issue}");
    }
    // The license is no reason: the downloads would have declared it.
    assert!(!issue.contains("license"), "{issue}");
    Ok(())
}
