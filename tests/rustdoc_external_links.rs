//! Links in Rust documentation to the standard library and to dependencies.
use {
    anyhow::Result,
    tokio::{fs, process::Command},
};

const MANIFEST: &str = r#"[package]
name = "harbour"
version = "0.1.0"
[dependencies]
sea-chart = "1"
old-chart = { package = "sea-chart", version = "0.9" }
tide = "2"
dredge = { git = "https://example.org/dredge" }
"#;

const LOCK: &str = r#"version = 4
[[package]]
name = "dredge"
version = "0.3.0"
source = "git+https://example.org/dredge#0123"
[[package]]
name = "harbour"
version = "0.1.0"
dependencies = ["dredge", "sea-chart 0.9.4", "sea-chart 1.2.0", "tide"]
[[package]]
name = "sea-chart"
version = "0.9.4"
source = "registry+https://github.com/rust-lang/crates.io-index"
[[package]]
name = "sea-chart"
version = "1.2.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
[[package]]
name = "tide"
version = "2.1.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;

const LIBRARY: &str = r#"//! Reads [`Table::high`] with [`std::sync::Arc`], [`Vec`] and [`tide`].
//! Not [`sea_chart::Map`] or [`dredge::Bucket`].
use tide::Table;
pub mod currents {
    //! Has a [`Whirl`] in an [`std::sync::Arc`].
    use tide::wave::*;
}
"#;

#[tokio::test]
async fn items_of_other_crates_link_to_their_documentation() -> Result<()> {
    let source = tempfile::tempdir()?;
    fs::create_dir(source.path().join("src")).await?;
    for (path, text) in [
        ("Cargo.toml", MANIFEST),
        ("Cargo.lock", LOCK),
        (
            "README.md",
            "# Harbour\n\nHas a [`tide::Table`] of a [String].\n",
        ),
        ("src/lib.rs", LIBRARY),
    ] {
        fs::write(source.path().join(path), text).await?;
    }
    let output = tempfile::tempdir()?;
    let built = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path().join("build"))
        .output()
        .await?;
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let site = output.path().join("build/site");
    let library = fs::read_to_string(
        site.join("code/rust/harbour/library/modules/harbour/index.html"),
    )
    .await?;
    let library = library.replace("&amp;", "&");
    let tide = "https://docs.rs/tide/2.1.0/tide/";
    let std = "https://doc.rust-lang.org/std/";
    for address in [
        format!("{tide}?search=Table%3A%3Ahigh&go_to_first=true"),
        format!("{std}?search=sync%3A%3AArc&go_to_first=true"),
        format!("{std}?search=Vec&go_to_first=true"),
        format!("\"{tide}\""),
    ] {
        assert!(library.contains(&address), "{address}: {library}");
    }
    // Which version is meant is not known, or where it is documented.
    for unknown in ["docs.rs/sea-chart", "docs.rs/dredge"] {
        assert!(!library.contains(unknown), "{unknown}: {library}");
    }
    // A glob import does not tell which crate has a name.
    let currents =
        fs::read_to_string(site.join(
            "code/rust/harbour/library/modules/harbour/currents/index.html",
        ))
        .await?;
    assert!(!currents.contains("search=Whirl"), "{currents}");
    assert!(currents.contains("search=sync"), "{currents}");
    let home = fs::read_to_string(site.join("index.html")).await?;
    assert!(
        home.contains(&format!("{tide}?search=Table")),
        "{home}"
    );
    assert!(home.contains("of a [String]"), "{home}");
    Ok(())
}
