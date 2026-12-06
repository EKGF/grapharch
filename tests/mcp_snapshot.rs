use {
    anyhow::{Result, ensure},
    serde_json::Value,
    std::{process::Stdio, time::Duration},
    tempfile::tempdir,
    tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        process::{ChildStdout, Command},
    },
};

const SUBJECT: &str = "urn:test:sample-package";

#[tokio::test]
async fn mcp_reports_only_the_pinned_repository_facts() -> Result<()> {
    let directory = tempdir()?;
    let store = directory.path().join("store");
    let input = directory.path().join("package.ttl");
    let source = r#"<urn:test:sample-package>
        a <https://ekgf.org/ontology/grapharch#CodePackage> ;
        <http://www.w3.org/2000/01/rdf-schema#label> "Original name" ."#;
    for contents in [
        source.to_owned(),
        source.replace("Original name", "Changed name"),
    ] {
        async_fs_io::write_bytes(&input, (contents).as_ref()).await?;
        let collect = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["publication", "collect", "--store"])
            .arg(&store)
            .args([
                "--project",
                "urn:test:project",
                "--collector",
                "urn:test:collector",
                "--kind",
                "rdf",
                "--source",
            ])
            .arg(&input)
            .output()
            .await?;
        ensure!(
            collect.status.success(),
            "{}",
            String::from_utf8_lossy(&collect.stderr)
        );
        if async_fs_io::try_exists(directory.path().join("snapshot")).await? {
            break;
        }
        let snapshot = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["publication", "snapshot", "--store"])
            .arg(&store)
            .output()
            .await?;
        ensure!(
            snapshot.status.success(),
            "{}",
            String::from_utf8_lossy(&snapshot.stderr)
        );
        async_fs_io::write_bytes(
            directory.path().join("snapshot"),
            (snapshot.stdout).as_ref(),
        )
        .await?;
    }
    let snapshot =
        tokio::fs::read_to_string(directory.path().join("snapshot")).await?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "mcp", "--store"])
        .arg(&store)
        .args(["--snapshot", snapshot.trim()])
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
    assert_eq!(
        packages["result"]["structuredContent"]["results"][0],
        SUBJECT
    );
    input.write_all(format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"describe_subject","arguments":{{"iri":"{SUBJECT}"}}}}}}"#,
    ).as_bytes()).await?;
    input.write_all(b"\n").await?;
    let described = response(&mut output).await?;
    let facts = &described["result"]["structuredContent"];
    assert_eq!(facts["snapshot"], snapshot.trim());
    assert!(facts.to_string().contains("Original name"));
    assert!(!facts.to_string().contains("Changed name"));
    drop(input);
    assert!(
        tokio::time::timeout(Duration::from_secs(10), child.wait())
            .await??
            .success()
    );
    Ok(())
}

async fn response(output: &mut BufReader<ChildStdout>) -> Result<Value> {
    let mut line = String::new();
    ensure!(
        tokio::time::timeout(
            Duration::from_secs(10),
            output.read_line(&mut line)
        )
        .await?? >
            0,
        "MCP process closed stdout before responding",
    );
    Ok(serde_json::from_str(&line)?)
}
