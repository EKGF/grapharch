//! A project that declares its targets sets each property on the project, a
//! target or a profile. One on the wrong resource would do nothing, so the
//! build says where it belongs.
use {
    crate::harbour,
    anyhow::Result,
    std::process::Output,
    tokio::process::Command,
};

/// Build the website of the harbour with `more` in its definitions.
async fn build(more: &str) -> Result<(bool, String)> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    harbour::write(
        &source,
        &format!("{}\n{more}\n", harbour::separate()),
    )?;
    let output: Output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--target", "urn:example:site"])
        .arg(&source)
        .arg("--output")
        .arg(root.path().join("output"))
        .output()
        .await?;
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    ))
}

#[tokio::test]
async fn the_message_names_the_setting_and_both_places() -> Result<()> {
    let (passed, message) =
        build("<urn:example:site> ga:siteSearch false .").await?;
    assert!(!passed, "{message}");
    assert!(
        message.contains(
            ".ttl: ga:siteSearch is on the target <urn:example:site>, but it \
             belongs on the profile <urn:example:site-profile>"
        ),
        "{message}"
    );
    Ok(())
}

#[tokio::test]
async fn one_message_lists_every_misplaced_setting() -> Result<()> {
    let (passed, message) = build(
        "<urn:example:site-profile> ga:footerText \"Harbour\" ; ga:edition \
         \"2\" .\n<urn:example:site> ga:accentColor \"#123456\" .",
    )
    .await?;
    assert!(!passed, "{message}");
    for expected in [
        "3 settings",
        "ga:footerText is on the profile <urn:example:site-profile>, but it \
         belongs on the target <urn:example:site>",
        "ga:edition is on the profile <urn:example:site-profile>, but it \
         belongs on the project <urn:example:project>",
        "ga:accentColor is on the target <urn:example:site>, but it belongs \
         on a <https://ekgf.org/ontology/artifact-governance#Authority>",
    ] {
        assert!(message.contains(expected), "{expected}\n{message}");
    }
    Ok(())
}

#[tokio::test]
async fn settings_in_their_place_are_built() -> Result<()> {
    let (passed, message) = build(
        "<urn:example:site-profile> ga:siteSearch false .\n<urn:example:site> \
         ga:footerText \"Harbour\" .\n<urn:example:project> ga:edition \"2\" .",
    )
    .await?;
    assert!(passed, "{message}");
    Ok(())
}
