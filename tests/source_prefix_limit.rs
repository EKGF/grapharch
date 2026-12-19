//! A website counts each distinct prefix binding of its RDF source files
//! once, however many files repeat it. A site over the limit fails with the
//! count, the limit and the files that contribute most; `--max-prefixes` or
//! `ga:maxSourcePrefixes` raises it.
use {
    anyhow::Result,
    std::{fmt::Write as _, path::Path},
    tokio::process::Command,
};

/// `files` ontology files that each declare the same ten prefixes, plus
/// `own` prefixes nothing else declares, and an overlay ending in `overlay`.
fn source(
    root: &Path,
    files: usize,
    own: usize,
    overlay: &str,
) -> Result<std::path::PathBuf> {
    let source = root.join("source");
    std::fs::create_dir_all(source.join(".grapharch"))?;
    for file in 0..files {
        let mut text = String::from(
            "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: \
             <http://www.w3.org/2000/01/rdf-schema#> .\n",
        );
        for shared in 0..8 {
            writeln!(
                text,
                "@prefix s{shared}: <https://example.org/shared/{shared}#> ."
            )?;
        }
        for own in 0..own {
            writeln!(
                text,
                "@prefix o{file}x{own}: \
                 <https://example.org/own/{file}/{own}#> ."
            )?;
        }
        writeln!(
            text,
            "s0:C{file} a owl:Class ; rdfs:label \"Class {file}\"@en ."
        )?;
        std::fs::write(source.join(format!("part{file:02}.ttl")), text)?;
    }
    std::fs::write(
        source.join(".grapharch/project.ttl"),
        format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
             .\n<urn:example:overlay> a ga:SiteOverlay ; ga:disableRenderer \
             ga:OwlClassDiagramRenderer, ga:TypstRenderer{overlay} .\n"
        ),
    )?;
    Ok(source)
}

/// Whether a strict build succeeds, and what it printed.
async fn build(
    files: usize,
    own: usize,
    overlay: &str,
    arguments: &[&str],
) -> Result<(bool, String)> {
    let root = tempfile::tempdir()?;
    let source = source(root.path(), files, own, overlay)?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .args(arguments)
        .arg(&source)
        .arg("--output")
        .arg(root.path().join("output"))
        .output()
        .await?;
    Ok((
        result.status.success(),
        String::from_utf8_lossy(&result.stderr).into_owned(),
    ))
}

#[tokio::test]
async fn sixty_files_repeating_ten_prefixes_declare_ten() -> Result<()> {
    let (built, stderr) = build(60, 0, "", &[]).await?;
    assert!(built, "{stderr}");
    // Exactly ten: a limit of ten admits them and nine does not.
    let (built, stderr) = build(60, 0, "", &["--max-prefixes", "10"]).await?;
    assert!(built, "{stderr}");
    let (built, stderr) = build(60, 0, "", &["--max-prefixes", "9"]).await?;
    assert!(!built);
    assert!(
        stderr.contains("10 distinct prefix bindings"),
        "{stderr}"
    );
    Ok(())
}

#[tokio::test]
async fn a_site_over_the_limit_fails_until_the_setting_is_raised() -> Result<()>
{
    // Ten shared bindings and three of each file's own.
    let (built, stderr) =
        build(2, 3, " ; ga:maxSourcePrefixes 12", &[]).await?;
    assert!(!built);
    for expected in [
        "16 distinct prefix bindings",
        "limit of 12",
        "part00.ttl",
        "part01.ttl",
        "o1x0: <https://example.org/own/1/0#>",
        "--max-prefixes",
        "ga:maxSourcePrefixes",
    ] {
        assert!(stderr.contains(expected), "{expected}: {stderr}");
    }
    let (built, stderr) =
        build(2, 3, " ; ga:maxSourcePrefixes 16", &[]).await?;
    assert!(built, "{stderr}");
    // The command line takes precedence over the project file.
    let (built, stderr) = build(2, 3, " ; ga:maxSourcePrefixes 12", &[
        "--max-prefixes",
        "16",
    ])
    .await?;
    assert!(built, "{stderr}");
    Ok(())
}

#[tokio::test]
async fn the_limit_must_be_a_positive_integer() -> Result<()> {
    for value in ["0", "\"many\""] {
        let overlay = format!(" ; ga:maxSourcePrefixes {value}");
        let (built, stderr) = build(1, 0, &overlay, &[]).await?;
        assert!(!built);
        assert!(stderr.contains("maxSourcePrefixes"), "{stderr}");
    }
    Ok(())
}

/// A configured `ga:Project` website takes the same property and option.
#[tokio::test]
async fn a_configured_project_sets_the_limit() -> Result<()> {
    for (limit, option, succeeds) in [
        (12, None, false),
        (16, None, true),
        (12, Some("16"), true),
        (16, Some("12"), false),
    ] {
        let root = tempfile::tempdir()?;
        let source = source(root.path(), 2, 3, "")?;
        std::fs::write(
            source.join("index.md"),
            "# Harbour\n\nThe model.\n",
        )?;
        std::fs::write(
            source.join(".grapharch/project.ttl"),
            format!(
                "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                 .\n@prefix dct: <http://purl.org/dc/terms/> \
                 .\n<urn:example:project> a ga:Project ; dct:title \
                 \"Harbour\" ; ga:maxSourcePrefixes {limit} ; ga:target \
                 <urn:example:target> .\n<urn:example:target> a ga:Target ; \
                 ga:profile <urn:example:profile> ; ga:scope \
                 <urn:example:scope> ; ga:renderer ga:WebsiteRenderer ; \
                 ga:destination \"site\" .\n<urn:example:scope> a ga:Scope \
                 .\n<urn:example:profile> a ga:Profile ; ga:disableRenderer \
                 ga:TypstRenderer .\n"
            ),
        )?;
        let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
        command.args(["build", "--offline"]);
        if let Some(option) = option {
            command.args(["--max-prefixes", option]);
        }
        let result = command
            .arg(&source)
            .arg("--output")
            .arg(root.path().join("output"))
            .output()
            .await?;
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(
            result.status.success(),
            succeeds,
            "{limit} {option:?}: {stderr}"
        );
        assert_eq!(
            stderr.contains("16 distinct prefix bindings"),
            !succeeds,
            "{limit} {option:?}: {stderr}"
        );
    }
    Ok(())
}
