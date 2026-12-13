use tokio::process::Command;

#[tokio::test]
async fn independent_commands_collect_reopen_and_export_the_same_dataset()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("intro.md");
    let store = dir.path().join("store");
    let export = dir.path().join("dataset.nq");
    async_fs_io::write_bytes(
        &source,
        ("# Introduction\n\nDocumentation from a CLI invocation.\n").as_ref(),
    )
    .await?;
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "collect", "--store"])
        .arg(&store)
        .args([
            "--project",
            "urn:project",
            "--collector",
            "urn:collector",
            "--kind",
            "markdown",
            "--source",
        ])
        .arg(&source)
        .output()
        .await?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "snapshot", "--store"])
        .arg(&store)
        .output()
        .await?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)?
            .trim()
            .starts_with("urn:grapharch:snapshot:")
    );
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "export", "--store"])
        .arg(&store)
        .arg("--output")
        .arg(&export)
        .output()
        .await?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(async_fs_io::metadata(export).await?.len() > 0);
    Ok(())
}

#[tokio::test]
async fn independent_assembly_and_plan_commands_use_a_validated_revision()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = dir.path().join("store");
    let project = "urn:example:ontology-project";
    let collect = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "collect", "--store"])
        .arg(&store)
        .args([
            "--project",
            project,
            "--collector",
            "urn:collector:definitions",
            "--kind",
            "rdf",
            "--source",
            "tests/fixtures/publication/projects.ttl",
        ])
        .output()
        .await?;
    assert!(
        collect.status.success(),
        "{}",
        String::from_utf8_lossy(&collect.stderr)
    );
    let assembled = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "assemble", "--store"])
        .arg(&store)
        .args(["--project", project])
        .output()
        .await?;
    assert!(
        assembled.status.success(),
        "{}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    let revision = String::from_utf8(assembled.stdout)?;
    let planned = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "plan", "--store"])
        .arg(&store)
        .args(["--project", project, "--revision", revision.trim(), "--all"])
        .output()
        .await?;
    assert!(
        planned.status.success(),
        "{}",
        String::from_utf8_lossy(&planned.stderr)
    );
    let result = String::from_utf8(planned.stdout)?;
    assert_eq!(
        result
            .lines()
            .filter(|line| line.starts_with("plan="))
            .count(),
        3
    );
    assert_eq!(
        result
            .lines()
            .filter(|line| line.starts_with("snapshot="))
            .count(),
        3
    );
    Ok(())
}

#[tokio::test]
async fn rendering_restarts_from_the_persisted_plan_after_source_removal()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = dir.path().join("store");
    let source = dir.path().join("project.ttl");
    let root = dir.path().join("publications");
    let project = "urn:example:ontology-project";
    async_fs_io::write_bytes(
        &source,
        (include_str!("fixtures/publication/projects.ttl")).as_ref(),
    )
    .await?;
    let collect = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "collect", "--store"])
        .arg(&store)
        .args([
            "--project",
            project,
            "--collector",
            "urn:collector:definitions",
            "--kind",
            "rdf",
            "--source",
        ])
        .arg(&source)
        .output()
        .await?;
    assert!(
        collect.status.success(),
        "{}",
        String::from_utf8_lossy(&collect.stderr)
    );
    let assemble = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "assemble", "--store"])
        .arg(&store)
        .args(["--project", project])
        .output()
        .await?;
    assert!(assemble.status.success());
    let revision = String::from_utf8(assemble.stdout)?;
    let plan = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "plan", "--store"])
        .arg(&store)
        .args([
            "--project",
            project,
            "--revision",
            revision.trim(),
            "--target",
            "urn:example:spec",
        ])
        .output()
        .await?;
    assert!(
        plan.status.success(),
        "{}",
        String::from_utf8_lossy(&plan.stderr)
    );
    let plan = String::from_utf8(plan.stdout)?;
    let id = plan
        .lines()
        .find_map(|line| line.strip_prefix("plan="))
        .ok_or_else(|| anyhow::anyhow!("missing plan"))?;
    let snapshot = plan
        .lines()
        .find_map(|line| line.strip_prefix("snapshot="))
        .ok_or_else(|| anyhow::anyhow!("missing plan snapshot"))?;
    async_fs_io::remove_file(source).await?;
    let render = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "render", "--store"])
        .arg(&store)
        .args(["--plan", id, "--snapshot", snapshot, "--output-root"])
        .arg(&root)
        .output()
        .await?;
    assert!(
        render.status.success(),
        "{}",
        String::from_utf8_lossy(&render.stderr)
    );
    assert!(
        tokio::fs::read_to_string(root.join("build/spec/index.html"))
            .await?
            .contains("Shared introduction.")
    );
    Ok(())
}

#[tokio::test]
async fn w3c_collection_requires_its_original_publication_url_before_opening_store()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = dir.path().join("store");
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "collect", "--store"])
        .arg(&store)
        .args([
            "--project",
            "urn:project:w3c",
            "--collector",
            "urn:collector:w3c",
            "--kind",
            "w3c-specification",
            "--source",
            "examples/w3c-rdf12-n-triples/source.html",
        ])
        .env("RUST_LOG", "off")
        .output()
        .await?;
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("source-url"));
    assert!(output.stdout.is_empty());
    assert!(!store.exists());
    Ok(())
}

#[test]
fn build_policy_flags_are_global_and_mutually_exclusive() {
    use {
        clap::Parser,
        grapharch::{
            cli::Cli,
            publication::core::{
                build_policy::BuildPolicy,
                diagnostics::Severity,
            },
        },
    };
    let parse = |flags: &[&str]| {
        let mut args = vec![
            "grapharch",
            "publication",
            "validate",
            "--definitions",
            "unused.ttl",
        ];
        args.extend_from_slice(flags);
        Cli::try_parse_from(args)
    };
    assert_eq!(parse(&[]).unwrap().policy(), BuildPolicy::Lenient);
    assert_eq!(
        parse(&["--strict"]).unwrap().policy(),
        BuildPolicy::Strict { threshold: Severity::Error }
    );
    assert_eq!(
        parse(&["--strict=warning"]).unwrap().policy(),
        BuildPolicy::Strict { threshold: Severity::Warning }
    );
    assert_eq!(
        parse(&["--fail-fast"]).unwrap().policy(),
        BuildPolicy::FailFast
    );
    assert!(parse(&["--strict=fatal"]).is_err());
    assert!(parse(&["--keep-going"]).is_err());
    let conflict = Cli::try_parse_from([
        "grapharch",
        "--fail-fast",
        "--strict",
        "publication",
        "validate",
        "--definitions",
        "unused.ttl",
    ]);
    assert!(
        conflict
            .err()
            .unwrap()
            .to_string()
            .contains("cannot be used with")
    );
}

#[tokio::test]
async fn markdown_collection_never_requests_images_of_hosts_not_allowed()
-> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("image.md");
    let store = root.path().join("store");
    std::fs::write(
        &source,
        "# Image\n\n![Unavailable](https://127.0.0.1:0/missing.svg)\n",
    )?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
    command
        .args([
            "publication",
            "collect",
            "--kind",
            "markdown",
            "--project",
            "urn:cli:image",
            "--collector",
            "urn:cli:markdown",
            "--store",
        ])
        .arg(&store)
        .arg("--source")
        .arg(&source)
        .env("NO_PROXY", "*")
        .env_remove("HTTPS_PROXY")
        .env_remove("HTTP_PROXY")
        .env_remove("ALL_PROXY")
        .kill_on_drop(true);
    // A hang guard, not a speed requirement: CI runners can start the CLI
    // slowly.
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(120),
        command.output(),
    )
    .await??;
    // Without a profile allowing its host, the image is never requested,
    // so an unreachable host cannot fail collection.
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let dataset =
        grapharch::publication::core::dataset::Dataset::open(store).await?;
    let mut rows = dataset
        .select(
            "PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT ?body \
             WHERE { GRAPH ?g { ?fragment a ga:Fragment; ga:body ?body } } \
             LIMIT 1"
                .into(),
        )
        .await?;
    assert!(
        rows.next().await?.is_some(),
        "the Markdown is retained"
    );
    let mut assets = dataset
        .select(
            "PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT ?asset \
             WHERE { GRAPH ?g { ?asset a ga:BinaryAsset } } LIMIT 1"
                .into(),
        )
        .await?;
    assert!(
        assets.next().await?.is_none(),
        "an image of a host not on the allowlist is not collected"
    );
    Ok(())
}
