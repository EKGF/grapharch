//! The Fletcher engine; the restored-graph pipeline test lives in the app's
//! `tests/collecting/fletcher_pipeline.rs`, because it needs the registries.
use super::*;

#[tokio::test]
async fn fletcher_engine_rejects_unpinned_includes_and_multiple_diagrams()
-> Result<()> {
    let packages = tempfile::tempdir()?;
    for (name, version) in [
        ("fletcher", "0.6.0"),
        ("cetz", "0.5.3"),
        ("oxifmt", "1.0.0"),
    ] {
        async_fs_io::ensure_dir(
            packages.path().join("preview").join(name).join(version),
        )
        .await?;
    }
    let fixture = packages.path().join("preview/fletcher/0.6.0");
    async_fs_io::write_bytes(
        fixture.join("typst.toml"),
        ("[package]\nname = \"fletcher\"\nversion = \"0.6.0\"\nentrypoint = \
          \"lib.typ\"\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        fixture.join("lib.typ"),
        ("#let diagram = [Source → GraphArch]").as_ref(),
    )
    .await?;
    let compiler = engine::Assets::load(Some(packages.path()), None).await?;
    for invalid in [
        r#"#import "@preview/fletcher:0.5.8": diagram
#diagram"#,
        r#"#import "@preview/fletcher:0.6.0": diagram
#include "/secrets.typ""#,
        r#"#import "@preview/fletcher:0.6.0": diagram
#diagram
#pagebreak()
#diagram"#,
    ] {
        assert!(
            engine::svg(
                &compiler,
                "diagram.typ",
                invalid,
                &Default::default()
            )
            .is_err(),
            "{invalid}"
        );
    }
    Ok(())
}
