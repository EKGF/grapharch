//! What links to a Rust item in a page that is not Rust documentation.
use {
    anyhow::Result,
    std::path::Path,
    tokio::{fs, process::Command},
};

/// Build a repository from `files`, and give its quality report and the
/// page at `page`.
async fn build(files: &[(&str, &str)], page: &str) -> Result<(String, String)> {
    let source = tempfile::tempdir()?;
    for (path, text) in files {
        let path = source.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).await?;
        fs::write(path, text).await?;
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
    Ok((
        fs::read_to_string(site.join("references.nq")).await?,
        read(&site, page).await?,
    ))
}

async fn read(site: &Path, page: &str) -> Result<String> {
    Ok(fs::read_to_string(site.join(page)).await?)
}

const MANIFEST: (&str, &str) = (
    "Cargo.toml",
    "[package]\nname='harbour'\nversion='0.1.0'\n",
);

#[tokio::test]
async fn brackets_in_prose_are_text_unless_they_name_an_item() -> Result<()> {
    let (references, page) = build(
        &[
            MANIFEST,
            ("src/lib.rs", "pub struct Berth;\n"),
            ("README.md", "# Harbour\n"),
            (
                "docs/guide.md",
                "# Guide\n\nThe [`Berth`], [`dredge`] and [`Tide::High`] at \
                 [low water], named <urn:n>.\n",
            ),
        ],
        "docs/guide/index.html",
    )
    .await?;
    assert!(page.contains("struct/harbour/Berth/"), "{page}");
    for text in [
        "[<code>dredge</code>]",
        "[<code>Tide::High</code>]",
        "[low water]",
        "urn:n",
    ] {
        assert!(page.contains(text), "{text}: {page}");
    }
    assert!(
        !references.contains("#BrokenLink>"),
        "{references}"
    );
    Ok(())
}

#[tokio::test]
async fn a_word_links_to_the_page_beside_it() -> Result<()> {
    let (references, page) = build(
        &[
            MANIFEST,
            ("src/lib.rs", "pub mod tides {}\n"),
            ("README.md", "# Harbour\n"),
            ("docs/README.mdx", "# Overview\n\n## Depths\n"),
            ("docs/tides.mdx", "# Tides\n"),
            (
                "docs/moorings.mdx",
                "# Moorings\n\nSee [the overview](README), [the \
                 depths](README#depths) and [the tides](tides).\n",
            ),
        ],
        "docs/moorings/index.html",
    )
    .await?;
    assert!(page.contains(">the overview</a>"), "{page}");
    assert!(
        page.contains("#depths\">the depths</a>"),
        "{page}"
    );
    assert!(
        page.contains("href=\"../../docs/tides/\""),
        "{page}"
    );
    assert!(
        !references.contains("#BrokenLink>"),
        "{references}"
    );
    Ok(())
}

#[tokio::test]
async fn an_item_path_is_not_the_name_of_a_file() -> Result<()> {
    let (references, page) = build(
        &[
            MANIFEST,
            (
                "src/lib.rs",
                "pub mod quay { pub struct Crane; }\n",
            ),
            (
                "README.md",
                "# Harbour\n\n[Lifting](harbour::quay::Crane) and \
                 [sinking](harbour::quay::Gone).\n",
            ),
        ],
        "index.html",
    )
    .await?;
    assert!(page.contains(">Lifting</a>"), "{page}");
    assert_eq!(
        references.matches("#BrokenLink>").count(),
        1,
        "{references}"
    );
    assert!(references.contains("harbour::quay::Gone"));
    assert!(!references.contains("does not exist in the repository"));
    Ok(())
}

#[tokio::test]
async fn an_included_readme_is_read_as_rust_documentation() -> Result<()> {
    let readme = ("README.md", "# Harbour\n\nHas a [`Gone`].\n");
    for (library, broken) in [
        ("#![doc = include_str!(\"../README.md\")]\n", true),
        ("//! The harbour.\n", false),
    ] {
        let (references, _) = build(
            &[MANIFEST, ("src/lib.rs", library), readme],
            "index.html",
        )
        .await?;
        assert_eq!(
            references.contains("#BrokenLink>"),
            broken,
            "{library}"
        );
    }
    Ok(())
}
