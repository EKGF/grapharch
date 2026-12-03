//! A zero-configuration build without `--strict` warns instead of failing on
//! content a target cannot draw; `--strict` keeps failing.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {anyhow::Result, site_fixture::prepare, tokio::process::Command};

async fn build(
    strict: bool,
) -> Result<(std::process::Output, tempfile::TempDir)> {
    let (root, source) = prepare("lenient-content")?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
    command.args(["build", "--offline"]);
    if strict {
        command.arg("--strict");
    }
    let output = command
        .arg(&source)
        .arg("--output")
        .arg(root.path().join("output"))
        .output()
        .await?;
    Ok((output, root))
}

#[tokio::test]
async fn unsupported_diagrams_and_raw_html_warn_in_a_lenient_build()
-> Result<()> {
    let (output, root) = build(false).await?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("flowcharts only"), "{stderr}");
    assert!(
        stderr.contains("unsupported-raw-html"),
        "{stderr}"
    );
    let home =
        std::fs::read_to_string(root.path().join("output/site/index.html"))?;
    assert!(
        home.contains("stateDiagram-v2"),
        "the diagram stays its source: {home}"
    );
    Ok(())
}

#[tokio::test]
async fn unsupported_diagrams_fail_a_strict_build() -> Result<()> {
    let (output, _root) = build(true).await?;
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("flowcharts only")
    );
    Ok(())
}
