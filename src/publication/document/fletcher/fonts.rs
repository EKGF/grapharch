//! Deterministic, explicitly provisioned fonts with bounded asynchronous reads.
use {
    anyhow::{Context, Result, ensure},
    sha2::{Digest, Sha256},
    std::path::Path,
    tokio::io::AsyncReadExt,
    typst::{foundations::Bytes, text::Font},
    typst_kit::fonts::FontStore,
};

pub(super) async fn load(
    root: &Path,
    fonts: &mut FontStore,
    digest: &mut Sha256,
) -> Result<()> {
    let mut directory = tokio::fs::read_dir(root)
        .await
        .context("read GRAPHARCH_TYPST_FONTS")?;
    let mut paths = Vec::new(); // bounded: 64 configured font files.
    while let Some(entry) = directory.next_entry().await? {
        if !entry
            .path()
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "ttf" | "otf" | "ttc" | "otc"
                )
            })
        {
            continue;
        }
        ensure!(
            paths.len() < 64 && entry.file_type().await?.is_file(),
            "Typst font directory exceeds 64 font files or contains a \
             non-regular font"
        );
        paths.push(entry.path());
    }
    paths.sort();
    let mut remaining = 32 * 1024 * 1024;
    let mut faces = 0;
    digest.update(b"grapharch-configured-fonts-v1");
    for path in paths {
        let mut bytes = Vec::new(); // bounded by the total font-byte budget.
        tokio::fs::File::open(&path)
            .await?
            .take((remaining + 1) as u64)
            .read_to_end(&mut bytes)
            .await?;
        ensure!(
            bytes.len() <= remaining,
            "Typst fonts exceed 32 MiB"
        );
        remaining -= bytes.len();
        digest.update(Sha256::digest(&bytes));
        let before = faces;
        for font in Font::iter(Bytes::new(bytes)) {
            faces += 1;
            ensure!(faces <= 128, "Typst fonts exceed 128 faces");
            let info = font.info().clone();
            fonts.push((font, info));
        }
        ensure!(
            faces > before,
            "invalid Typst font {}",
            path.display()
        );
    }
    Ok(())
}
