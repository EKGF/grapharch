//! A publication with more quality issues than its report lists still
//! builds: the first issues are listed and the rest are counted in one
//! summary issue as severe as the worst of them.
use {anyhow::Result, tokio::process::Command};

/// Eleven files of one hundred individuals each, none with a description,
/// so every individual is a quality issue.
fn source(root: &std::path::Path) -> std::path::PathBuf {
    let source = root.join("source");
    std::fs::create_dir_all(source.join(".grapharch")).unwrap();
    for file in 0..11 {
        let mut text = String::from(
            "@prefix ex: <https://example.org/v#> .\n@prefix owl: \
             <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: \
             <http://www.w3.org/2000/01/rdf-schema#> .\n",
        );
        for individual in 0..100 {
            text.push_str(&format!(
                "ex:i{file}_{individual} a owl:NamedIndividual ; rdfs:label \
                 \"Individual {file} {individual}\" .\n"
            ));
        }
        std::fs::write(source.join(format!("part{file:02}.ttl")), text)
            .unwrap();
    }
    std::fs::write(
        source.join(".grapharch/project.ttl"),
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
         .\n<urn:example:overlay> a ga:SiteOverlay ;\n    ga:disableRenderer \
         ga:OwlClassDiagramRenderer .\n",
    )
    .unwrap();
    source
}

#[tokio::test]
async fn issues_beyond_the_listed_budget_are_summarised() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = source(root.path());
    let output = root.path().join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .arg(&source)
        .arg("--output")
        .arg(&output)
        .output()
        .await?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{stderr}");
    let graph = std::fs::read_to_string(output.join("documentation.nq"))?;
    assert!(
        graph.contains("quality-issues-not-listed") &&
            graph.contains("further quality issues are not listed"),
        "{stderr}"
    );
    assert!(
        std::fs::read_to_string(output.join("site/quality-issues.html"))?
            .contains("further quality issues are not listed")
    );
    // The total and the number of the kind are those of all issues.
    let total: usize = stderr
        .lines()
        .find_map(|line| line.split_once(" quality issue(s), "))
        .expect("the total")
        .0
        .replace(',', "")
        .parse()?;
    assert!(total >= 1100, "{stderr}");
    assert!(
        stderr.contains("missing-source-definition: 1,1") &&
            stderr.contains(" of them listed in the report"),
        "{stderr}"
    );
    Ok(())
}
