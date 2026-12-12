//! Source file formats recognised by extension, shared by discovery and the
//! collectors that read them.
use {anyhow::Result, std::path::Path};

/// The media type of a supported local image.
pub(crate) fn image_mime(path: &Path) -> Result<&'static str> {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("svg") => Ok("image/svg+xml"),
        Some("png") => Ok("image/png"),
        Some("jpg" | "jpeg") => Ok("image/jpeg"),
        _ => anyhow::bail!("local Markdown image must be SVG, PNG, or JPEG"),
    }
}

/// Whether a source is a published PDF artifact.
pub(crate) fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}
