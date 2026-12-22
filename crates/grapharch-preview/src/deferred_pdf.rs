//! The stand-in for a PDF that a preview build did not compile.

/// A preview build writes [`DeferredPdf::BYTES`] where a build writes a PDF.
/// Links, routes and manifests stay those of the real build; the preview
/// server never sends the stand-in, but compiles the PDF when it is opened.
pub struct DeferredPdf;

impl DeferredPdf {
    /// A PDF header, so the file counts as one, and a comment naming it.
    pub const BYTES: &'static [u8] =
        b"%PDF-1.7\n% grapharch serve compiles this PDF when it is opened\n";

    pub(crate) fn has_length(length: u64) -> bool {
        length == Self::BYTES.len() as u64
    }
}
