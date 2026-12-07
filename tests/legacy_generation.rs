//! The legacy CLI awaits native generation and releases temporary source trees.
use {anyhow::Result, tokio::process::Command};

async fn generate(retain_sources: bool) -> Result<()> {
    let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
    let input = root.path().join("input");
    let temporary = root.path().join("temporary");
    async_fs_io::ensure_dir(&input).await?;
    async_fs_io::write_bytes(input.join("document with spaces.md"), b"# A registered document\n\nLegacy generation reads this file through the registry.\n").await?;
    async_fs_io::ensure_dir(&temporary).await?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
    command
        .current_dir(root.path())
        .env("TMPDIR", &temporary)
        .env("TMP", &temporary)
        .env("TEMP", &temporary)
        .arg("--file")
        .arg(&input)
        .arg("generate")
        .arg("--pdf")
        .arg("book.pdf");
    if retain_sources {
        command.arg("--typst").arg("sources");
    }
    let result = command.output().await?;
    let pdf = if result.status.success() {
        async_fs_io::read_bounded(root.path().join("book.pdf"), 8 * 1024 * 1024)
            .await?
    } else {
        Vec::new()
    };
    let source_exists =
        async_fs_io::try_exists(root.path().join("sources/main.typ")).await?;
    let mut entries = async_fs_io::DirectoryReader::open(&temporary).await?;
    let temporary_empty = entries.next().await?.is_none();
    drop(entries);
    root.remove().await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(pdf.starts_with(b"%PDF-"));
    assert_eq!(source_exists, retain_sources);
    assert!(
        temporary_empty,
        "native generation left its temporary source tree behind"
    );
    Ok(())
}

#[tokio::test]
async fn retained_typst_sources_are_written_by_the_awaited_generator()
-> Result<()> {
    generate(true).await
}

#[tokio::test]
async fn temporary_typst_sources_are_removed_before_generation_returns()
-> Result<()> {
    generate(false).await
}
