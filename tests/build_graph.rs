//! `grapharch query` and `grapharch mcp` read the documentation graph that a
//! build wrote.
use {
    anyhow::{Result, ensure},
    serde_json::Value,
    std::{
        path::Path,
        process::{Output, Stdio},
        time::Duration,
    },
    tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        process::{ChildStdout, Command},
    },
};

const PACKAGES: &str = "SELECT DISTINCT ?package WHERE { GRAPH ?graph { \
                        ?package a \
                        <https://ekgf.org/ontology/grapharch#CodePackage> } }";

fn grapharch(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
    command.current_dir(root);
    command
}

fn passed(output: &Output) -> Result<String> {
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout.clone())?)
}

/// A Rust package, with a query beside it.
fn package() -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    for (path, text) in [
        ("site/README.md", "# Harbour\n"),
        (
            "site/Cargo.toml",
            "[package]\nname = \"harbour\"\nversion = \"0.1.0\"\nedition = \
             \"2024\"\ndescription = \"Berths and tides\"\n",
        ),
        ("site/src/lib.rs", "//! Berths.\n"),
        ("packages.rq", PACKAGES),
    ] {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, text)?;
    }
    Ok(root)
}

#[tokio::test]
async fn a_query_reads_the_graph_of_the_last_build_or_a_named_one() -> Result<()>
{
    let root = package()?;
    let site = root.path().join("site");
    let missing = grapharch(&site)
        .args(["query", "../packages.rq"])
        .output()
        .await?;
    assert!(!missing.status.success());
    let message = String::from_utf8_lossy(&missing.stderr);
    assert!(
        message.contains("documentation.nq") &&
            message.contains("grapharch build"),
        "{message}"
    );

    passed(
        &grapharch(&site)
            .args(["build", "--offline"])
            .output()
            .await?,
    )?;
    let graph = site.join(".grapharch/output/documentation.nq");
    let before = std::fs::read(&graph)?;
    let last = passed(
        &grapharch(&site)
            .args(["query", "../packages.rq"])
            .output()
            .await?,
    )?;
    assert_eq!(last.lines().count(), 1, "{last}");
    assert!(last.starts_with("?package=<"), "{last}");
    let named = passed(
        &grapharch(root.path())
            .args(["query", "packages.rq"])
            .arg(&graph)
            .output()
            .await?,
    )?;
    assert_eq!(named, last);
    assert_eq!(
        std::fs::read(&graph)?,
        before,
        "a query changes nothing"
    );
    Ok(())
}

#[tokio::test]
async fn mcp_serves_the_facts_of_the_last_build() -> Result<()> {
    let root = package()?;
    let site = root.path().join("site");
    passed(
        &grapharch(&site)
            .args(["build", "--offline"])
            .output()
            .await?,
    )?;
    let mut child = grapharch(&site)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut input = child.stdin.take().expect("piped input");
    let mut output = BufReader::new(child.stdout.take().expect("piped output"));
    input.write_all(concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
        "\n",
    ).as_bytes()).await?;
    assert_eq!(response(&mut output).await?["id"], 1);
    input.write_all(concat!(
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_packages","arguments":{}}}"#,
        "\n",
    ).as_bytes()).await?;
    let packages = response(&mut output).await?;
    let packages = &packages["result"]["structuredContent"]["results"];
    assert_eq!(packages.as_array().map(Vec::len), Some(1));
    let package = packages[0].as_str().unwrap();
    input.write_all(format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"describe_subject","arguments":{{"iri":"{package}"}}}}}}"#,
    ).as_bytes()).await?;
    input.write_all(b"\n").await?;
    let described = response(&mut output).await?;
    let facts = &described["result"]["structuredContent"];
    assert!(
        facts.to_string().contains("Berths and tides"),
        "{facts}"
    );
    drop(input);
    assert!(
        tokio::time::timeout(Duration::from_secs(60), child.wait())
            .await??
            .success()
    );
    Ok(())
}

async fn response(output: &mut BufReader<ChildStdout>) -> Result<Value> {
    let mut line = String::new();
    ensure!(
        tokio::time::timeout(
            Duration::from_secs(60),
            output.read_line(&mut line)
        )
        .await?? >
            0,
        "MCP process closed stdout before responding",
    );
    Ok(serde_json::from_str(&line)?)
}
