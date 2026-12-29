//! The live check of GraphArch's own gallery: `packaging/ci_candidate.py test
//! --group showcases` runs it in the documentation workflow.
use {
    anyhow::{Context, Result},
    grapharch::app::showcases::{self, ShowcaseVersion},
    grapharch_core::{dataset::Dataset, network::Network},
    std::path::Path,
};

/// The stack of the thread that builds the showcases: the futures of a build
/// nest deeply, as in the `grapharch` program.
const BUILD_STACK_BYTES: usize = 16 * 1024 * 1024;

/// Build the showcases of GraphArch at `version`, and write their report, the
/// graphs and the artifacts to `output`, where the workflow finds them.
fn verify_live(version: ShowcaseVersion, output: &'static str) -> Result<()> {
    std::thread::Builder::new()
        .stack_size(BUILD_STACK_BYTES)
        .spawn(move || {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?
                .block_on(async {
                    let report = showcases::verify_gallery(
                        // Offline, the showcases of remote sources are left
                        // out instead of verified.
                        Dataset::memory()?.with_network(Network::online()),
                        Path::new("examples"),
                        "urn:grapharch:docs",
                        Path::new(output),
                        version,
                    )
                    .await?;
                    for case in &report.cases {
                        println!(
                            "{}: {}",
                            case.id,
                            if case.succeeded { "passed" } else { "failed" }
                        );
                    }
                    anyhow::ensure!(
                        !report.cases.is_empty(),
                        "no showcase was verified"
                    );
                    report.ensure_success()
                })
        })?
        .join()
        .ok()
        .context("the build of the showcases panicked")?
}

/// Every change is verified with fixed commits, so a failure is a fault of
/// GraphArch.
#[test]
#[ignore = "live acceptance of every showcase; requires network"]
fn every_live_showcase_builds() -> Result<()> {
    verify_live(
        ShowcaseVersion::Fixed,
        "output/showcase-verification",
    )
}

/// Every night: a repository that a showcase follows may have changed.
#[test]
#[ignore = "live check of other repositories; requires network"]
fn every_followed_showcase_builds_at_its_newest_commit() -> Result<()> {
    verify_live(ShowcaseVersion::Newest, "output/newest-showcases")
}

#[tokio::test]
async fn a_failed_showcase_keeps_the_report_and_the_other_showcases()
-> Result<()> {
    let root = tempfile::tempdir()?;
    std::fs::write(
        root.path().join("showcases.ttl"),
        r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
<urn:gallery:project> ga:showcase <urn:case:first>, <urn:case:second> .
<urn:case:first> a ga:Showcase; ga:slug "first"; ga:showcaseRunner ga:AuthoredShowcaseRunner; ga:source "missing-first.ttl" .
<urn:case:second> a ga:Showcase; ga:slug "second"; ga:showcaseRunner ga:AuthoredShowcaseRunner; ga:source "missing-second.ttl" .
"#,
    )?;
    let output = tempfile::tempdir()?;
    let verified = showcases::verify_gallery(
        Dataset::memory()?,
        root.path(),
        "urn:gallery:project",
        output.path(),
        ShowcaseVersion::Fixed,
    )
    .await?;
    assert!(
        verified.ensure_success().is_err(),
        "unexpected showcase failures must fail CI"
    );
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(
        output.path().join("report.json"),
    )?)?;
    assert_eq!(report, serde_json::to_value(&verified)?);
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["succeeded"], false);
    let cases = report["cases"].as_array().unwrap();
    assert_eq!(
        cases.len(),
        2,
        "the first failure must not abandon remaining cases"
    );
    let evidence =
        std::fs::read_to_string(output.path().join("verification.nq"))?;
    for id in ["urn:case:first", "urn:case:second"] {
        assert!(
            cases
                .iter()
                .any(|case| case["id"] == id && case["succeeded"] == false)
        );
        assert!(evidence.contains(id));
    }
    assert!(evidence.contains("http://www.w3.org/ns/shacl#ValidationResult"));
    Ok(())
}
