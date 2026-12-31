//! `grapharch ekgid` prints a new EKGID: a UUID URN of version 7 in lower
//! case. Each one is new, later ones sort after earlier ones, and no file is
//! written.
use {
    anyhow::Result,
    std::{path::Path, process::Output, time::Duration},
    tokio::process::Command,
};

async fn run(directory: &Path, arguments: &[&str]) -> Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("ekgid")
        .args(arguments)
        .current_dir(directory)
        .output()
        .await?)
}

/// The EKGIDs that a successful run printed, one on each line.
async fn ekgids(directory: &Path, arguments: &[&str]) -> Result<Vec<String>> {
    let output = run(directory, arguments).await?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout)?;
    assert!(text.ends_with('\n'), "{text:?}");
    Ok(text.lines().map(str::to_owned).collect())
}

/// The rule of the EKGF ontologies, as their shapes state it.
fn is_ekgid(text: &str) -> bool {
    regex::Regex::new(
        "^urn:uuid:[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$",
    )
    .unwrap()
    .is_match(text)
}

/// The milliseconds since 1970 that an EKGID starts with.
fn milliseconds(ekgid: &str) -> u128 {
    let digits: String = ekgid["urn:uuid:".len()..]
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(12)
        .collect();
    u128::from_str_radix(&digits, 16).unwrap()
}

fn now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

#[tokio::test]
async fn it_prints_one_valid_ekgid_that_starts_with_the_time_of_now()
-> Result<()> {
    let directory = tempfile::tempdir()?;
    let before = now();
    let printed = ekgids(directory.path(), &[]).await?;
    let after = now();
    let [ekgid] = printed.as_slice() else {
        panic!("{printed:?}")
    };
    assert!(is_ekgid(ekgid), "{ekgid}");
    assert!(
        (before..=after).contains(&milliseconds(ekgid)),
        "{ekgid}"
    );
    Ok(())
}

#[tokio::test]
async fn every_call_prints_another_one_that_sorts_after_the_earlier_ones()
-> Result<()> {
    let directory = tempfile::tempdir()?;
    let mut printed = Vec::new();
    for _ in 0..4 {
        printed.extend(ekgids(directory.path(), &[]).await?);
        // The order of two that are made in the same millisecond by two
        // processes is random.
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    let mut sorted = printed.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted, printed);
    Ok(())
}

#[tokio::test]
async fn it_prints_as_many_as_asked_in_the_order_they_were_made() -> Result<()>
{
    let directory = tempfile::tempdir()?;
    for arguments in [["--count", "500"], ["-n", "500"]] {
        let printed = ekgids(directory.path(), &arguments).await?;
        assert_eq!(printed.len(), 500);
        assert!(printed.iter().all(|ekgid| is_ekgid(ekgid)));
        let mut sorted = printed.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted, printed);
    }
    let none = run(directory.path(), &["--count", "0"]).await?;
    assert!(!none.status.success());
    assert!(none.stdout.is_empty());
    Ok(())
}

#[tokio::test]
async fn it_writes_no_file() -> Result<()> {
    let directory = tempfile::tempdir()?;
    std::fs::write(
        directory.path().join("use-case.ttl"),
        "[] a <https://ekgf.org/ontology/use-case#UseCase> .\n",
    )?;
    ekgids(directory.path(), &["--count", "3"]).await?;
    let names: Vec<_> = std::fs::read_dir(directory.path())?
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["use-case.ttl"]);
    assert_eq!(
        std::fs::read_to_string(directory.path().join("use-case.ttl"))?,
        "[] a <https://ekgf.org/ontology/use-case#UseCase> .\n"
    );
    Ok(())
}
