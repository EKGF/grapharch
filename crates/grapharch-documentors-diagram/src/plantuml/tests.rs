//! The PlantUML renderer; the restored-graph pipeline test lives in the
//! app's `tests/collecting/plantuml_pipeline.rs`, because it needs the
//! registries.
use super::*;

#[tokio::test]
async fn missing_local_renderer_is_an_actionable_error_without_download_fallback()
 {
    let missing =
        std::env::temp_dir().join("grapharch-no-such-plantuml-executable");
    let error = runner::version(missing.as_os_str())
        .await
        .expect_err("renderer must be installed explicitly");
    assert!(format!("{error:#}").contains("never downloads a renderer"));
}

#[cfg(unix)]
#[tokio::test]
async fn renderer_output_and_identity_are_bounded_and_validated() {
    let program = OsStr::new("/bin/sh");
    let error = runner::run(
        program,
        &["-c", "printf abcdefghijklmnopqrstuvwxyz"],
        b"",
        8,
    )
    .await
    .expect_err("oversized output must fail");
    assert!(format!("{error:#}").contains("output exceeds byte budget"));
    assert!(runner::version(OsStr::new("/bin/echo")).await.is_err());
}

#[tokio::test]
#[ignore = "requires an explicitly installed local PlantUML and Graphviz"]
async fn installed_plantuml_produces_repeatable_valid_svg_without_remote_includes()
-> Result<()> {
    let program = OsStr::new("plantuml");
    let source =
        "@startuml\nclass Example [[/concept/example/#definition]]\n@enduml\n";
    let renderer = LocalRenderer::new(program);
    let first = renderer.svg(source).await?;
    let second = renderer.svg(source).await?;
    assert_eq!(first, second);
    grapharch_core::image_assets::validate(&first, "image/svg+xml")?;
    assert!(
        renderer
            .svg(
                "@startuml\n!includeurl \
                 https://example.org/never-fetch\nclass A\n@enduml\n"
            )
            .await
            .is_err()
    );
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn local_renderer_reuses_one_bounded_pipe_for_multiple_diagrams()
-> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir()?;
    let executable = root.path().join("recorded-pipe");
    async_fs_io::write_bytes(&executable, (r##"#!/bin/sh
if [ "$PLANTUML_SECURITY_PROFILE" != SANDBOX ]; then exit 2; fi
if [ "$1" = -preproc ]; then cat >/dev/null; printf '@startuml\nrecorded-pipe\n@enduml\n'; exit 0; fi
count=0
while IFS= read -r line; do
  if [ "$line" = @enduml ]; then
    count=$((count + 1))
    printf '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40" data-render="%s"><rect width="90" height="30"/></svg>GRAPHARCH-PLANTUML-END\r\n' "$count" || exit $?
  fi
done
"##).as_ref()).await?;
    let mut permissions =
        async_fs_io::metadata(&executable).await?.permissions();
    permissions.set_mode(0o755);
    async_fs_io::set_permissions(&executable, permissions).await?;
    let renderer = LocalRenderer::new(executable.as_os_str());
    assert_eq!(
        renderer.version().await?,
        "PlantUML version recorded-pipe"
    );
    let first = renderer.svg("@startuml\nclass First\n@enduml\n").await?;
    let second = renderer.svg("@startuml\nclass Second\n@enduml\n").await?;
    assert!(std::str::from_utf8(&first)?.contains("data-render=\"1\""));
    assert!(std::str::from_utf8(&second)?.contains("data-render=\"2\""));
    assert!(!std::str::from_utf8(&second)?.contains("GRAPHARCH-PLANTUML-END"));
    let named = renderer
        .svg(
            "' authored preamble\n@startuml named-diagram\nclass \
             Named\n@enduml\n",
        )
        .await?;
    assert!(std::str::from_utf8(&named)?.contains("data-render=\"3\""));
    for _ in 3..128 {
        renderer.svg("@startuml\nclass Bounded\n@enduml\n").await?;
    }
    let restarted = renderer
        .svg("@startuml\nclass Restarted\n@enduml\n")
        .await?;
    assert!(
        std::str::from_utf8(&restarted)?.contains("data-render=\"1\""),
        "a process must restart after its bounded request count"
    );
    Ok(())
}
