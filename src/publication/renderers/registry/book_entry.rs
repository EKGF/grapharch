//! Entry points of the native book worker process, which compiles bookshelf
//! PDFs outside the publishing process.
use {anyhow::Result, std::path::Path};

/// Prepare the compiler assets a book worker process reuses.
pub(crate) async fn prepare_book_worker(root: &Path) -> Result<()> {
    crate::publication::renderers::bookshelf::book_worker::prepare(root).await
}

/// Compile one prepared book in a worker process.
pub(crate) async fn compile_book(root: &Path, main: &str) -> Result<()> {
    crate::publication::renderers::bookshelf::book_worker::compile(root, main)
        .await
}

/// The digest identifying the book compiler, for book fingerprints.
pub(crate) fn book_compiler_fingerprint() -> String {
    crate::publication::renderers::bookshelf::shelf::compiler_digest()
}
