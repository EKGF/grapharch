//! Rustdoc links resolve through retained Rust observations and selected pages.
use {
    anyhow::Result,
    grapharch::publication::{
        dataset::Dataset,
        quick_build::{BuildOptions, BuildRequest},
        render::{PublishOutcome, Publisher},
    },
    tokio::fs,
};

#[tokio::test]
async fn rustdoc_shortcuts_imports_and_methods_survive_source_deletion()
-> Result<()> {
    let source = tempfile::tempdir()?;
    fs::create_dir(source.path().join("src")).await?;
    fs::write(
        source.path().join("Cargo.toml"),
        "[package]\nname='catalog'\nversion='0.1.0'\n",
    )
    .await?;
    fs::write(source.path().join("README.md"), "# Catalog\n\nSee [`StoreIri`], [a store][StoreIri], [`StoreIri::new()`], and [the type](struct@StoreIri). Also [`StoreIri::write()`]. Also [`types::inner::r#type`], [`Address`], [`types::StoreIri`] and [mapped][api].\n\n[api]: crate::StoreIri\n\n[handbook](https://example.org/handbook)\n\n`[NotALink]`\n").await?;
    fs::write(
        source.path().join("src/lib.rs"),
        r#"//! See [`StoreIri`].
pub use types::StoreIri;
pub use types::StoreIri as Address;
pub mod child {
    use super::types::StoreIri as Alias;
    /// See [`Alias`] and [`super::types::StoreIri`].
    pub fn build() {}
}
pub mod types {
    pub use inner::StoreIri;
    mod inner {
        /// See [`Self::new()`] and [`crate::StoreIri`] and [root type][root].
        ///
        /// [root]: crate::StoreIri
        pub struct StoreIri;
        pub struct r#type;
        impl StoreIri {
            /// Create a [`Self`].
            pub fn new() -> Self { Self }
        }
    }
    mod writer;
}
"#,
    )
    .await?;
    fs::create_dir(source.path().join("src/types")).await?;
    fs::write(
        source.path().join("src/types/writer.rs"),
        r#"use super::inner::StoreIri as LocalType;
impl LocalType {
    /// Write a [`LocalType`] and return a [`Self`].
    pub fn write(&self) {}
}
"#,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().into(),
        output:  output.path().join("build"),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let archive = output.path().join("graph.nq");
    dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .render(&plan, output.path())
        .await?
    else {
        panic!("website expected")
    };
    let home = fs::read_to_string(site.directory.join("index.html")).await?;
    assert!(
        home.contains(
            "href=\"code/rust/catalog/library/struct/catalog/types/inner/\
             StoreIri/\""
        ),
        "shortcut must link to the defining Code page"
    );
    assert!(home.contains(
        "href=\"code/rust/catalog/library/method/catalog/types/inner/StoreIri/\
         new/\""
    ));
    assert!(home.contains(
        "href=\"code/rust/catalog/library/method/catalog/types/inner/StoreIri/\
         write/\""
    ));
    assert!(home.contains("<code>types::inner::r#type</code></a>"));
    assert!(home.contains(">a store</a>"));
    assert!(home.contains(">mapped</a>"));
    assert!(home.contains("https://example.org/handbook"));
    assert!(home.contains("[NotALink]"));
    let item = fs::read_to_string(site.directory.join(
        "code/rust/catalog/library/struct/catalog/types/inner/StoreIri/index.\
         html",
    ))
    .await?;
    assert!(
        item.contains("/method/catalog/types/inner/StoreIri/new/"),
        "associated item must have its own page"
    );
    assert!(item.contains("<code>Self::new()</code></a>"));
    assert!(item.contains("<code>crate::StoreIri</code></a>"));
    assert!(item.contains(">root type</a>"));
    let writer = fs::read_to_string(site.directory.join(
        "code/rust/catalog/library/method/catalog/types/inner/StoreIri/write/\
         index.html",
    ))
    .await?;
    assert!(writer.contains("<code>LocalType</code></a>"));
    assert!(writer.contains("<code>Self</code></a>"));
    let child = fs::read_to_string(site.directory.join(
        "code/rust/catalog/library/function/catalog/child/build/index.html",
    ))
    .await?;
    assert!(child.contains("<code>Alias</code></a>"));
    assert!(child.contains("<code>super::types::StoreIri</code></a>"));
    let refs = fs::read_to_string(site.directory.join("references.nq")).await?;
    assert!(refs.contains("rustdoc:StoreIri"));
    assert!(refs.contains("PageLink"));
    Ok(())
}

#[tokio::test]
async fn missing_and_ambiguous_rustdoc_links_follow_the_link_policy()
-> Result<()> {
    for (reference, declarations, reason) in [
        (
            "Missing",
            "pub struct Present;",
            "unresolved Rustdoc reference Missing",
        ),
        (
            "Token",
            "pub enum Token {}\npub fn Token() {}\nimpl Token { pub fn new() \
             -> Self { unimplemented!() } }",
            "ambiguous Rustdoc reference Token",
        ),
    ] {
        let source = tempfile::tempdir()?;
        fs::create_dir(source.path().join("src")).await?;
        fs::write(
            source.path().join("Cargo.toml"),
            "[package]\nname='catalog'\nversion='0.1.0'\n",
        )
        .await?;
        fs::write(
            source.path().join("README.md"),
            format!("# Catalog\n\nSee [`{reference}`].\n"),
        )
        .await?;
        fs::write(source.path().join("src/lib.rs"), declarations).await?;
        let output = tempfile::tempdir()?;
        let strict =
            tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
                .args(["build", "--offline", "--strict"])
                .arg(source.path())
                .arg("--output")
                .arg(output.path().join("strict"))
                .output()
                .await?;
        assert!(
            !strict.status.success(),
            "strict build must reject {reference}"
        );
        assert!(
            String::from_utf8_lossy(&strict.stderr).contains(reason),
            "{}",
            String::from_utf8_lossy(&strict.stderr)
        );
        let lenient =
            tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
                .args(["build", "--offline"])
                .arg(source.path())
                .arg("--output")
                .arg(output.path().join("lenient"))
                .output()
                .await?;
        assert!(
            lenient.status.success(),
            "{}",
            String::from_utf8_lossy(&lenient.stderr)
        );
        let records = fs::read_to_string(
            output.path().join("lenient/site/references.nq"),
        )
        .await?;
        if reference == "Token" {
            let method = fs::read_to_string(output.path().join(
                "lenient/site/code/rust/catalog/library/method/catalog/Token/\
                 new/index.html",
            ))
            .await?;
            assert!(
                method.contains("/enum/catalog/Token/"),
                "method breadcrumb must use the observed type owner"
            );
        }
        assert!(records.contains("BrokenLink"));
        assert!(records.contains(reason));
    }
    Ok(())
}

#[tokio::test]
async fn imported_enum_variant_links_resolve_in_strict_publications()
-> Result<()> {
    let source = tempfile::tempdir()?;
    fs::create_dir(source.path().join("src")).await?;
    fs::write(
        source.path().join("Cargo.toml"),
        "[package]\nname='catalog'\nversion='0.1.0'\n",
    )
    .await?;
    fs::write(
        source.path().join("README.md"),
        "# Catalog\n\nSee [`Failure::TooDeep`].\n",
    )
    .await?;
    fs::write(
        source.path().join("src/lib.rs"),
        r#"
pub use errors::Failure;
mod errors {
    pub enum Failure {
        /// The traversal exceeds its limit.
        TooDeep,
        /// The value cannot be interpreted.
        Opaque { code: u8 },
    }
}
pub mod nesting {
    use crate::Failure;
    /// May return [`Failure::TooDeep`] or [`Failure::Opaque`].
    pub fn descend() {}
}
"#,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let strict = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path().join("build"))
        .output()
        .await?;
    assert!(
        strict.status.success(),
        "{}",
        String::from_utf8_lossy(&strict.stderr)
    );
    let page = fs::read_to_string(output.path().join(
        "build/site/code/rust/catalog/library/function/catalog/nesting/\
         descend/index.html",
    ))
    .await?;
    assert!(page.contains("/variant/catalog/errors/Failure/TooDeep/"));
    assert!(page.contains("/variant/catalog/errors/Failure/Opaque/"));
    Ok(())
}
