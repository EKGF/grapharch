//! The public Code chapter renders implementation notes without pretending that
//! restricted Rust symbols have generated pages.
use {anyhow::Result, std::path::Path, tokio::fs};

const MODULES: &[&str] = &[
    "crates/grapharch-core/src/dataset/backend/remote/quads",
    "crates/grapharch-class-diagram/src/expression/read",
    "crates/grapharch-documentor-support/src/namespace_bindings",
    "crates/grapharch-documentor-support/src/source_prefixes",
    "crates/grapharch-core/src/markdown_outline",
    "src/app/quick_build/ontology_membership",
    "src/app/quick_build/pdf_grouping",
    "crates/grapharch-core/src/reference",
    "crates/grapharch-core/src/reference/namespace_target",
    "crates/grapharch-core/src/stable_route",
    "crates/grapharch-known-vocabularies/src/lib",
];

/// Use the repository's own module-level documentation. The notes refer to
/// implementation details, so a Code publication has no pages for those names.
#[tokio::test]
async fn implementation_notes_render_without_broken_code_links() -> Result<()> {
    let source = tempfile::tempdir()?;
    let src = source.path().join("src");
    fs::create_dir(&src).await?;
    fs::write(
        source.path().join("Cargo.toml"),
        "[package]\nname='implementation-notes'\nversion='0.1.0'\n",
    )
    .await?;
    fs::write(
        source.path().join("README.md"),
        "# Implementation notes\n",
    )
    .await?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut library = String::new();
    for module in MODULES {
        let name = module.rsplit('/').next().unwrap();
        let source =
            fs::read_to_string(root.join(format!("{module}.rs"))).await?;
        library.push_str(&format!("pub mod {name} {{\n"));
        for line in source.lines().take_while(|line| line.starts_with("//!")) {
            library.push_str(line);
            library.push('\n');
        }
        library.push_str("}\n");
    }
    fs::write(src.join("lib.rs"), library).await?;

    let output = tempfile::tempdir()?;
    let build = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path())
        .output()
        .await?;
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let path = output.path().join(
        "site/code/rust/implementation-notes/library/modules/\
         implementation_notes/read/index.html",
    );
    let expression = fs::read_to_string(path).await?;
    for variant in ["Malformed", "OverBudget"] {
        let name = format!("Unreadable::{variant}");
        assert!(expression.contains(&name), "missing {name}");
    }
    Ok(())
}
