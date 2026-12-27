//! A website finds its public address, and says so when it does not.
use std::process::{Command, Output};

/// Build a one-page website offline, with only `variables` naming a host.
fn build(
    directory: &std::path::Path,
    arguments: &[&str],
    variables: &[(&str, &str)],
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
    command
        .args(["build", "--offline"])
        .args(arguments)
        .arg("--output")
        .arg(directory.join("output"))
        .arg(directory.join("source"));
    for name in [
        "GRAPHARCH_SITE_URL",
        "NETLIFY",
        "VERCEL",
        "READTHEDOCS",
        "CI_JOB_NAME",
    ] {
        command.env_remove(name);
    }
    let output = command
        .envs(variables.iter().copied())
        .output()
        .expect("run grapharch");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

async fn source() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    async_fs_io::create_dir(directory.path().join("source"))
        .await
        .unwrap();
    async_fs_io::write_bytes(
        directory.path().join("source/index.md"),
        b"# Orchard\n\nGrowing fruit.\n",
    )
    .await
    .unwrap();
    directory
}

async fn home(directory: &std::path::Path) -> String {
    tokio::fs::read_to_string(directory.join("output/site/index.html"))
        .await
        .unwrap()
}

#[tokio::test]
async fn a_website_takes_the_address_its_host_states() {
    let directory = source().await;
    let host = [("NETLIFY", "true"), ("URL", "https://orchard.example.org")];
    build(directory.path(), &[], &host);
    let page = home(directory.path()).await;
    assert!(
        page.contains(
            "rel=\"canonical\" href=\"https://orchard.example.org/\""
        )
    );
    assert!(page.contains(
        "property=\"og:image\" \
         content=\"https://orchard.example.org/social-cards/"
    ));

    // The command line states the address: it wins.
    build(
        directory.path(),
        &["--site-url", "https://stated.example.org/fruit/"],
        &host,
    );
    assert!(home(directory.path()).await.contains(
        "rel=\"canonical\" href=\"https://stated.example.org/fruit/\""
    ));
}

#[tokio::test]
async fn a_declared_address_wins_over_the_one_its_host_states() {
    let directory = source().await;
    async_fs_io::write_bytes(
        directory.path().join("source/mkdocs.yml"),
        b"site_name: Orchard\nsite_url: https://declared.example.org/\n\
          docs_dir: docs\n",
    )
    .await
    .unwrap();
    async_fs_io::create_dir(directory.path().join("source/docs"))
        .await
        .unwrap();
    async_fs_io::write_bytes(
        directory.path().join("source/docs/index.md"),
        b"# Orchard\n",
    )
    .await
    .unwrap();
    build(directory.path(), &[], &[(
        "GRAPHARCH_SITE_URL",
        "https://found.example.org/",
    )]);
    let page = home(directory.path()).await;
    assert!(page.contains("href=\"https://declared.example.org/\""));
    assert!(!page.contains("found.example.org"));
}

#[tokio::test]
async fn a_website_without_an_address_is_built_and_reported() {
    let directory = source().await;
    let quiet = build(directory.path(), &[], &[]);
    assert!(
        !String::from_utf8_lossy(&quiet.stderr).contains("site-address"),
        "a folder in no repository is not published anywhere"
    );
    for arguments in [&["init", "-q"][..], &["add", "."], &[
        "commit", "-qm", "fixture",
    ]] {
        let status = Command::new("git")
            .args(["-c", "user.name=Fixture"])
            .args(["-c", "user.email=fixture@example.org"])
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "core.hooksPath="])
            .args(arguments)
            .current_dir(directory.path().join("source"))
            .status()
            .unwrap();
        assert!(status.success());
    }
    let output = build(directory.path(), &["--strict=warning"], &[]);
    assert!(!home(directory.path()).await.contains("og:image\""));
    let said = String::from_utf8_lossy(&output.stderr).into_owned() +
        &String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("site-address-unknown"), "{said}");
    assert!(said.contains("--site-url"), "{said}");
}
