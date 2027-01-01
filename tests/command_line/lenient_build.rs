//! Content a target cannot draw (unsupported Mermaid kinds, raw HTML in the
//! PDF) is a quality issue: lenient builds publish it with a fallback,
//! `--strict=warning` publishes then fails, `--fail-fast` stops.
use {
    crate::site_fixture,
    anyhow::Result,
    site_fixture::prepare,
    tokio::process::Command,
};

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
    // An HTML link is an ordinary link, and no finding is on the page.
    assert!(
        home.contains("href=\"https://semver.org/\""),
        "{home}"
    );
    assert!(stderr.contains("<small>"), "{stderr}");
    assert!(!home.contains("markdown-alert-warning"), "{home}");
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

/// A made-up flowchart of 66 nodes and 114 edges, on whose routes the debug
/// assertions of the drawing library stopped.
const AWKWARD_ROUTES: &str =
    include_str!("../fixtures/mermaid/awkward-routes.mmd");

/// A made-up flowchart: each of `steps` leads to the next.
fn chain(steps: usize) -> String {
    let mut chart = String::from("flowchart LR\n");
    for step in 1..steps {
        chart.push_str(&format!("  S{} --> S{step}\n", step - 1));
    }
    chart
}

#[tokio::test]
async fn no_mermaid_diagram_ends_a_build() -> Result<()> {
    let (root, source) = prepare("lenient-content")?;
    let fence = |code: &str| format!("```mermaid\n{code}```\n\n");
    let mut page = String::from("---\ntitle: Diagrams\n---\n\n# Diagrams\n\n");
    page.push_str(&fence("flowchart LR\n  Harbour[unclosed\n"));
    page.push_str(&fence(&chain(140)));
    page.push_str(&fence(&format!(
        "flowchart LR\n  A --> B\n%% {}\n",
        "x".repeat(33 * 1024)
    )));
    page.push_str("## Large\n\n");
    page.push_str(&fence(AWKWARD_ROUTES));
    page.push_str("## Many\n\n");
    for boat in 0..20 {
        page.push_str(&fence(&format!(
            "flowchart LR\n  Boat{boat} --> Quay\n"
        )));
    }
    std::fs::write(source.join("diagrams.md"), page)?;
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--verbose"])
        .arg(&source)
        .arg("--output")
        .arg(root.path().join("output"))
        .output()
        .await?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    for (place, reason) in [
        ("README.md:5: ", "not Sequence"),
        ("diagrams.md:7: ", "invalid Mermaid"),
        ("diagrams.md:12: ", "140 nodes"),
        ("diagrams.md:155: ", "bytes"),
        (
            "diagrams.md:163: ",
            "arrows of a Mermaid diagram cross",
        ),
    ] {
        let issues: Vec<_> = stderr
            .lines()
            .filter(|line| line.contains(place) && line.contains(reason))
            .collect();
        assert_eq!(issues.len(), 1, "{place}{reason}: {stderr}");
    }
    let html = std::fs::read_to_string(
        root.path().join("output/site/diagrams/index.html"),
    )?;
    assert!(html.contains("Harbour[unclosed"), "{html}");
    assert_eq!(
        html.matches("alt=\"Documentation diagram\"").count(),
        21,
        "the other diagrams are drawn: {html}"
    );
    Ok(())
}
