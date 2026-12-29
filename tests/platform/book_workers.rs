#[tokio::test]
async fn book_worker_exits_when_its_coordinator_pipe_closes()
-> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let main = format!("book-{}.typ", "0".repeat(64));
    std::fs::write(root.path().join(&main), "#while true {}")?;
    let child = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["book-worker", "compile", "--root"])
        .arg(root.path())
        .arg("--main")
        .arg(main)
        .arg("--watch-parent")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        child.wait_with_output(),
    )
    .await??;
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("coordinator disconnected"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

/// The coordinator keeps its end of the pipe open until the worker ends, so a
/// worker that waits for it would hide its own error.
#[tokio::test]
async fn book_worker_reports_its_error_while_the_coordinator_waits()
-> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let main = format!("book-{}.typ", "0".repeat(64));
    std::fs::write(
        root.path().join(&main),
        "#panic(\"no such chapter\")",
    )?;
    let mut child =
        tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["book-worker", "compile", "--root"])
            .arg(root.path())
            .arg("--main")
            .arg(main)
            .arg("--watch-parent")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
    let coordinator = child.stdin.take();
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        child.wait_with_output(),
    )
    .await??;
    drop(coordinator);
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("no such chapter"), "{message}");
    Ok(())
}
