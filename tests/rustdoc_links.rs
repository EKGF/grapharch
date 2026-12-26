//! Rustdoc links resolve through retained Rust observations and selected pages.
use {
    anyhow::Result,
    grapharch::{
        app::quick_build::{BuildOptions, BuildRequest},
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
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
#[cfg(unix)]
pub struct Platform {
    /// Unix value.
    pub value: u32,
}
#[cfg(windows)]
pub struct Platform {
    /// Windows value.
    pub value: String,
}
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
        pub struct StoreIri {
            /// A stored value.
            pub value: u32,
            private_value: u32,
        }
        pub struct r#type;
        impl StoreIri {
            /// Create a [`Self`] with [`StoreIri::value`].
            pub fn new() -> Self { Self { value: 0, private_value: 0 } }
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
        output:  Some(output.path().join("build")),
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
    let constructor = fs::read_to_string(site.directory.join(
        "code/rust/catalog/library/method/catalog/types/inner/StoreIri/new/\
         index.html",
    ))
    .await?;
    assert!(constructor.contains("<code>StoreIri::value</code></a>"));
    let field = fs::read_to_string(site.directory.join(
        "code/rust/catalog/library/field/catalog/types/inner/StoreIri/value/\
         index.html",
    ))
    .await?;
    assert!(field.contains("A stored value."));
    assert!(
        !site
            .directory
            .join(
                "code/rust/catalog/library/field/catalog/types/inner/StoreIri/\
                 private_value/",
            )
            .exists()
    );
    let mut conditional_fields = fs::read_dir(
        site.directory
            .join("code/rust/catalog/library/field/catalog/Platform"),
    )
    .await?;
    let mut conditional_docs = Vec::new();
    while let Some(entry) = conditional_fields.next_entry().await? {
        let page = fs::read_to_string(entry.path().join("index.html")).await?;
        assert!(
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("value--cfg-")
        );
        conditional_docs.push(page);
    }
    assert_eq!(conditional_docs.len(), 2);
    for message in ["Unix value.", "Windows value."] {
        assert!(conditional_docs.iter().any(|page| page.contains(message)));
    }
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
    for (reference, declarations, reason, class) in [
        (
            "Missing",
            "pub struct Present;",
            "unresolved Rustdoc reference Missing",
            "BrokenLink",
        ),
        (
            "Token",
            "pub enum Token {}\npub fn Token() {}\nimpl Token { pub fn new() \
             -> Self { unimplemented!() } }",
            "ambiguous Rustdoc reference Token",
            "OutOfScopeItemLink",
        ),
    ] {
        let source = tempfile::tempdir()?;
        fs::create_dir(source.path().join("src")).await?;
        fs::write(
            source.path().join("Cargo.toml"),
            "[package]\nname='catalog'\nversion='0.1.0'\n",
        )
        .await?;
        fs::write(source.path().join("README.md"), "# Catalog\n").await?;
        fs::write(
            source.path().join("src/lib.rs"),
            format!("//! See [`{reference}`].\n{declarations}"),
        )
        .await?;
        let output = tempfile::tempdir()?;
        let strict =
            tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
                .args(["build", "--offline", "--strict"])
                .arg(source.path())
                .arg("--output")
                .arg(output.path().join("strict"))
                .output()
                .await?;
        // Only a name that nothing has is an error.
        assert_eq!(
            strict.status.success(),
            class != "BrokenLink",
            "{reference}: {}",
            String::from_utf8_lossy(&strict.stderr)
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
        assert!(records.contains(class));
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

#[tokio::test]
async fn links_to_items_without_a_page_do_not_fail_a_strict_build() -> Result<()>
{
    let source = tempfile::tempdir()?;
    fs::create_dir(source.path().join("src")).await?;
    fs::write(
        source.path().join("Cargo.toml"),
        r#"[package]
name = "catalog"
version = "0.1.0"
[dependencies]
tide-tables = "1"
[target.'cfg(unix)'.dependencies]
moorings = "1"
"#,
    )
    .await?;
    fs::write(
        source.path().join("README.md"),
        r#"# Catalog

See [`Shelf`], [`tide_tables::Tide`], [`moorings`] and [`String`].
Put it in [brackets].
"#,
    )
    .await?;
    fs::write(
        source.path().join("src/lib.rs"),
        r#"struct Shelf;
struct Secret;
/// Kept on a [`Shelf`] until [`Self::sort`].
#[derive(Default)]
pub struct Book;
impl Book {
    fn sort() {}
}
/// Starts as [`Book::default`].
pub fn open() {}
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
    let stderr = String::from_utf8_lossy(&strict.stderr);
    assert!(strict.status.success(), "{stderr}");
    let site = output.path().join("build/site");
    let references = fs::read_to_string(site.join("references.nq")).await?;
    // Three on the home page; the two links of the type and the one of the
    // function are on their own pages and that of the module.
    assert_eq!(
        references.matches("#UndocumentedItemLink>").count(),
        9
    );
    assert!(!references.contains("#BrokenLink>"));
    let graph =
        fs::read_to_string(output.path().join("build/documentation.nq"))
            .await?;
    assert!(graph.contains("catalog::Shelf"));
    assert!(!graph.contains("Secret"));
    let home = fs::read_to_string(site.join("index.html")).await?;
    assert!(home.contains("Put it in [brackets]."), "{home}");
    assert!(home.contains("<code>tide_tables::Tide</code>"));
    let report = fs::read_to_string(site.join("quality-issues.html")).await?;
    for reason in ["the crate tide_tables", "the crate moorings", "not public"]
    {
        assert!(report.contains(reason), "{reason}: {report}");
    }
    Ok(())
}
