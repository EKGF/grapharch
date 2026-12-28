//! The quick-start publication retains and documents source evidence.
use {
    anyhow::Result,
    std::{collections::BTreeSet, path::Path},
    tokio::{fs, process::Command},
};

async fn write(root: &Path, path: &str, content: &str) -> Result<()> {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).await?;
    fs::write(path, content).await?;
    Ok(())
}

#[tokio::test]
async fn cargo_workspace_source_becomes_a_linked_documentation_page()
-> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path();
    write(
        path,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/catalog\"]\n",
    )
    .await?;
    write(
        path,
        "crates/catalog/Cargo.toml",
        "[package]\nname = \"catalog\"\nversion = \"1.0.0\"\n[lib]\npath = \
         \"code/lib.rs\"\n",
    )
    .await?;
    write(
        path,
        "README.md",
        "# Catalog\n\nAuthored handbook.\n",
    )
    .await?;
    write(
        path,
        "crates/catalog/code/lib.rs",
        "//! Catalog types and operations.\n\npub mod category;\nmod hidden;\n",
    )
    .await?;
    write(
        path,
        "crates/catalog/code/category.rs",
        "/// The category recorded by the catalog.\npub struct \
         Category;\n\npub mod mapping {\n    /// Parse a category.\n    pub \
         fn parse(text: &str) {}\n    fn private_detail() {}\n}\n",
    )
    .await?;
    write(
        path,
        "crates/catalog/code/hidden.rs",
        "fn private_helper() {}\n",
    )
    .await?;
    // A source scan must not execute Cargo build scripts.
    write(
        path,
        "crates/catalog/build.rs",
        "this is not a buildable script",
    )
    .await?;

    let output = path.join("output/grapharch");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .arg(path)
        .arg("--output")
        .arg(&output)
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    let page = fs::read_to_string(
        output
            .join("site/code/rust/catalog/library/modules/catalog/index.html"),
    )
    .await?;
    assert!(page.contains("catalog (library)"));
    assert!(!page.contains("Rust ·"));
    let category = fs::read_to_string(output.join(
        "site/code/rust/catalog/library/modules/catalog/category/index.html",
    ))
    .await?;
    let mapping = fs::read_to_string(output.join(
        "site/code/rust/catalog/library/modules/catalog/category/mapping/\
         index.html",
    ))
    .await?;
    let item = fs::read_to_string(output.join(
        "site/code/rust/catalog/library/struct/catalog/category/Category/\
         index.html",
    ))
    .await?;
    assert!(category.contains("catalog::category::Category"));
    assert!(mapping.contains("catalog::category::mapping::parse"));
    assert!(category.contains("The category recorded by the catalog."));
    assert!(item.contains("crates/catalog/code/category.rs:2"));
    assert!(!page.contains("private_detail"));
    let home = fs::read_to_string(output.join("site/index.html")).await?;
    assert!(home.contains("Authored handbook."));
    assert!(
        home.contains("href=\"code/\""),
        "Code tab missing"
    );
    let graph = fs::read_to_string(output.join("documentation.nq")).await?;
    for fact in [
        "#RustModule>",
        "#RustDeclaration>",
        "#RustSourceFile>",
        "#sourceLine>",
        "#rustQualifiedName>",
        "Catalog types and operations.",
        "catalog::category::mapping::parse",
    ] {
        assert!(graph.contains(fact), "missing {fact}");
    }
    let digests: Vec<_> = graph
        .lines()
        .filter(|line| {
            line.starts_with("<urn:grapharch:file-version:") &&
                line.contains("#contentDigest>")
        })
        .map(|line| line.split('"').nth(1).unwrap())
        .collect();
    assert_eq!(digests.len(), 3);
    assert!(digests.iter().all(|digest| {
        digest.len() == 64 &&
            digest
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    }));
    let files: BTreeSet<_> = graph
        .lines()
        .filter(|line| {
            line.contains(
                "#type> <https://ekgf.org/ontology/grapharch#RustSourceFile>",
            )
        })
        .map(|line| line.split(' ').next().unwrap())
        .collect();
    assert_eq!(files.len(), 3, "{files:?}");
    assert!(
        files
            .iter()
            .all(|file| file.starts_with("<urn:grapharch:file:")),
        "{files:?}"
    );
    assert!(!graph.contains("private_helper"));
    Ok(())
}

/// The identifier of the file at `path`, and of its version.
fn versioned<'a>(graph: &'a str, path: &str) -> (&'a str, &'a str) {
    let part = |line: &'a str, index| line.split(' ').nth(index).unwrap();
    let named = format!("#filePath> \"{path}\"");
    let file = graph
        .lines()
        .find(|line| line.contains(&named))
        .map(|line| part(line, 0))
        .unwrap();
    let version = graph
        .lines()
        .find(|line| line.starts_with(file) && line.contains("#fileVersion>"))
        .map(|line| part(line, 2))
        .unwrap();
    (file, version)
}

#[tokio::test]
async fn an_edited_file_is_another_version_of_the_same_file() -> Result<()> {
    let root = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    write(root.path(), "README.md", "# Catalog\n").await?;
    write(
        root.path(),
        "Cargo.toml",
        "[package]\nname = \"catalog\"\nversion = \"1.0.0\"\n",
    )
    .await?;
    let mut graphs = Vec::new();
    for (name, code) in [
        ("before", "pub struct Berth;\n"),
        ("after", "pub struct Berth;\npub struct Quay;\n"),
    ] {
        write(root.path(), "src/lib.rs", code).await?;
        let site = output.path().join(name);
        build(root.path(), &site).await?;
        graphs.push(fs::read_to_string(site.join("documentation.nq")).await?);
    }
    let before = versioned(&graphs[0], "src/lib.rs");
    let after = versioned(&graphs[1], "src/lib.rs");
    assert_eq!(before.0, after.0);
    assert_ne!(before.1, after.1);
    Ok(())
}

#[tokio::test]
async fn source_links_require_matching_git_bytes_and_selected_checkout_root()
-> Result<()> {
    let repo = tempfile::tempdir()?;
    let root = repo.path();
    write(
        root,
        "Cargo.toml",
        "[package]\nname = \"catalog\"\nversion = \"1.0.0\"\n",
    )
    .await?;
    write(
        root,
        "src/lib.rs",
        "pub struct Tracked;\npub mod generated;\n",
    )
    .await?;
    write(
        root,
        "examples/nested/README.md",
        "# Scoped reference\n",
    )
    .await?;
    write(
        root,
        "examples/nested/src/lib.rs",
        "pub struct Unrelated;\n",
    )
    .await?;
    git(root, &["init", "--quiet"]).await?;
    git(root, &[
        "remote",
        "add",
        "origin",
        "https://github.com/example/catalog",
    ])
    .await?;
    git(root, &["add", "."]).await?;
    git(root, &[
        "-c",
        "user.email=fixture@example.org",
        "-c",
        "user.name=Fixture",
        "commit",
        "-qm",
        "Fixture",
    ])
    .await?;
    let commit = git(root, &["rev-parse", "HEAD"]).await?;
    write(
        root,
        "src/generated.rs",
        "/// Local evidence.\npub struct Local;\n",
    )
    .await?;
    let output = tempfile::tempdir()?;
    let checkout_out = output.path().join("checkout");
    build(root, &checkout_out).await?;
    let reference = fs::read_to_string(
        checkout_out
            .join("site/code/rust/catalog/library/modules/catalog/index.html"),
    )
    .await?;
    assert!(reference.contains("catalog::Tracked"));
    let tracked = fs::read_to_string(checkout_out.join(
        "site/code/rust/catalog/library/struct/catalog/Tracked/index.html",
    ))
    .await?;
    assert!(tracked.contains(&format!(
        "https://github.com/example/catalog/blob/{commit}/src/lib.rs#L1"
    )));
    let local = fs::read_to_string(checkout_out.join(
        "site/code/rust/catalog/library/struct/catalog/generated/Local/index.\
         html",
    ))
    .await?;
    assert!(local.contains("catalog::generated::Local"));
    assert!(local.contains("src/generated.rs:2"));
    assert!(!local.contains(&format!("/blob/{commit}/src/generated.rs")));

    let scoped_out = output.path().join("scoped");
    build(&root.join("examples/nested"), &scoped_out).await?;
    assert!(
        !scoped_out
            .join("site/code/rust/catalog/library/modules/catalog/index.html")
            .exists()
    );
    let graph = fs::read_to_string(scoped_out.join("documentation.nq")).await?;
    assert!(!graph.contains("catalog::Unrelated"));
    Ok(())
}

async fn build(source: &Path, output: &Path) -> Result<()> {
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .arg(source)
        .arg("--output")
        .arg(output)
        .output()
        .await?;
    anyhow::ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}

async fn git(root: &Path, args: &[&str]) -> Result<String> {
    let result = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .await?;
    anyhow::ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}
