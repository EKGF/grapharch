//! Content a target cannot draw (unsupported Mermaid kinds, raw HTML in the
//! PDF) is a quality issue: lenient builds publish it with a fallback,
//! `--strict=warning` publishes then fails, `--fail-fast` stops.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {anyhow::Result, site_fixture::prepare, tokio::process::Command};

async fn build(
    flag: Option<&str>,
) -> Result<(std::process::Output, tempfile::TempDir)> {
    let (root, source) = prepare("lenient-content")?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
    command.args(["build", "--offline"]);
    command.args(flag);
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
    let (output, root) = build(None).await?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains("supports flowcharts and state diagrams"),
        "{stderr}"
    );
    assert!(stderr.contains("raw-html-dropped"), "{stderr}");
    let home =
        std::fs::read_to_string(root.path().join("output/site/index.html"))?;
    assert!(
        home.contains("sequenceDiagram"),
        "the diagram stays its source: {home}"
    );
    Ok(())
}

#[tokio::test]
async fn unsupported_diagrams_fail_a_strict_build_after_publishing()
-> Result<()> {
    let (output, root) = build(Some("--strict=warning")).await?;
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("supports flowcharts and state diagrams")
    );
    assert!(root.path().join("output/site/index.html").is_file());
    let (output, root) = build(Some("--fail-fast")).await?;
    assert!(!output.status.success());
    assert!(!root.path().join("output/site/index.html").exists());
    Ok(())
}
