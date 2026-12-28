//! The quick RDF reference documents every named typed subject unless a
//! bound is configured. A bound from a site overlay
//! (`ga:maxReferenceSubjects`) or `--max-subjects` documents subjects in
//! source path order up to the bound and reports the rest as one quality
//! issue that counts them; it never stops the build.
use {
    anyhow::{Result, ensure},
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const OVERLAY: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                       .\n<urn:example:overlay> a ga:SiteOverlay ;\n    \
                       ga:disableRenderer ga:OwlClassDiagramRenderer";

/// Three files of four classes each, `Class 11` to `Class 34`, with an
/// overlay ending in `overlay`.
fn source(root: &Path, overlay: &str) -> PathBuf {
    let source = root.join("source");
    std::fs::create_dir_all(source.join(".grapharch")).unwrap();
    for file in 1..=3 {
        let mut text = String::from(
            "@prefix ex: <https://example.org/v#> .\n@prefix owl: \
             <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: \
             <http://www.w3.org/2000/01/rdf-schema#> .\n@prefix skos: \
             <http://www.w3.org/2004/02/skos/core#> .\n",
        );
        for class in 1..=4 {
            text.push_str(&format!(
                "ex:C{file}{class} a owl:Class ; rdfs:label \"Class \
                 {file}{class}\" ; skos:definition \"Class {file}{class} of \
                 the example.\" .\n"
            ));
        }
        std::fs::write(source.join(format!("part{file}.ttl")), text).unwrap();
    }
    std::fs::write(
        source.join(".grapharch/project.ttl"),
        format!("{OVERLAY}{overlay} .\n"),
    )
    .unwrap();
    source
}

struct Built {
    _root:  tempfile::TempDir,
    output: PathBuf,
    stderr: String,
}

impl Built {
    /// Whether any generated page mentions `text`.
    fn mentions(&self, text: &str) -> bool {
        fn walk(directory: &Path, text: &str) -> bool {
            std::fs::read_dir(directory).unwrap().any(|entry| {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, text)
                } else {
                    path.extension().is_some_and(|ext| ext == "html") &&
                        !path.ends_with("quality-issues.html") &&
                        std::fs::read_to_string(&path)
                            .unwrap()
                            .contains(text)
                }
            })
        }
        walk(&self.output.join("site"), text)
    }

    fn graph(&self) -> String {
        std::fs::read_to_string(self.output.join("documentation.nq")).unwrap()
    }
}

async fn build(overlay: &str, arguments: &[&str]) -> Result<Built> {
    let root = tempfile::tempdir()?;
    let source = source(root.path(), overlay);
    let output = root.path().join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .args(arguments)
        .arg(&source)
        .arg("--output")
        .arg(&output)
        .output()
        .await?;
    let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
    ensure!(result.status.success(), "{stderr}");
    Ok(Built { _root: root, output, stderr })
}

#[tokio::test]
async fn without_a_bound_every_subject_is_documented() -> Result<()> {
    let built = build("", &[]).await?;
    for class in ["Class 11", "Class 24", "Class 34"] {
        assert!(built.mentions(class), "{class}");
    }
    assert!(!built.graph().contains("reference-subjects-omitted"));
    Ok(())
}

#[tokio::test]
async fn an_overlay_bound_documents_the_first_subjects_and_counts_the_rest()
-> Result<()> {
    let built = build(" ;\n    ga:maxReferenceSubjects 5", &[]).await?;
    for class in ["Class 11", "Class 14", "Class 21"] {
        assert!(
            built.mentions(class),
            "{class} is within the bound"
        );
    }
    for class in ["Class 22", "Class 34"] {
        assert!(
            !built.mentions(class),
            "{class} is beyond the bound"
        );
    }
    let graph = built.graph();
    assert!(
        graph.contains("reference-subjects-omitted") &&
            graph.contains("7 more are omitted"),
        "the quality issue counts the omitted subjects"
    );
    assert!(
        built.stderr.contains("reference-subjects-omitted"),
        "{}",
        built.stderr
    );
    Ok(())
}

#[tokio::test]
async fn the_command_line_bound_takes_precedence() -> Result<()> {
    let built = build(" ;\n    ga:maxReferenceSubjects 5", &[
        "--max-subjects",
        "9",
    ])
    .await?;
    assert!(built.mentions("Class 31"));
    assert!(!built.mentions("Class 32"));
    assert!(built.graph().contains("3 more are omitted"));
    Ok(())
}

#[tokio::test]
async fn a_bound_must_be_a_positive_integer() -> Result<()> {
    for overlay in [
        " ;\n    ga:maxReferenceSubjects 0",
        " ;\n    ga:maxReferenceSubjects \"many\"",
    ] {
        let error = build(overlay, &[]).await.err().unwrap().to_string();
        assert!(error.contains("maxReferenceSubjects"), "{error}");
    }
    Ok(())
}
