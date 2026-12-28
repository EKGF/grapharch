//! The audited synchronous Typst boundary. All functions execute on bounded
//! blocking workers; no source graph or corpus is hydrated into this world.

use {
    super::pdf_standard::PdfConformance,
    anyhow::{Result, ensure},
    std::{path::PathBuf, sync::Arc},
    typst::{
        Library,
        LibraryExt,
        World,
        diag::FileError,
        foundations::{Bytes, Datetime, Duration},
        syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot},
        text::{Font, FontBook},
        utils::LazyHash,
    },
    typst_kit::fonts::{FontStore, embedded},
    typst_layout::PagedDocument,
};

pub struct Assets {
    library: LazyHash<Library>,
    // bounded: fixed embedded font assets, independent of graph/document size.
    fonts:   FontStore,
}

impl Assets {
    pub async fn load() -> Result<Arc<Self>> {
        tokio::task::spawn_blocking(|| {
            let mut fonts = FontStore::new();
            fonts.extend(embedded());
            ensure!(
                fonts.font(0).is_some(),
                "Typst requires the embedded font assets"
            );
            let liberation = grapharch_core::fonts::EMBEDDED
                .into_iter()
                .map(|bytes| {
                    Font::new(Bytes::new(bytes), 0)
                        .map(|font| {
                            let info = font.info().clone();
                            (font, info)
                        })
                        .ok_or_else(|| {
                            anyhow::anyhow!("invalid embedded PDF font")
                        })
                })
                .collect::<Result<Vec<_>>>()?;
            fonts.extend(liberation);
            Ok(Arc::new(Self {
                library: LazyHash::new(Library::default()),
                fonts,
            }))
        })
        .await?
    }
}

/// Typst memoizes layout in a cache that lives as long as the process and
/// grows with every document. Dropping this empties it, whether or not the
/// document compiled: the next document shares nothing with it.
struct TypstCache;

impl Drop for TypstCache {
    fn drop(&mut self) { comemo::evict(0); }
}

struct DocumentWorld<'fs> {
    filesystem: &'fs async_fs_io::BlockingFs,
    root:       PathBuf,
    assets:     Arc<Assets>,
    main:       FileId,
}

impl DocumentWorld<'_> {
    /// Resolves a project file below the publication root. Packages are never
    /// fetched: the rendered source is self-contained.
    fn path(&self, id: FileId) -> std::result::Result<PathBuf, FileError> {
        match id.root() {
            VirtualRoot::Project => Ok(id.vpath().realize(&self.root)?),
            VirtualRoot::Package(_) => {
                Err(FileError::NotFound(PathBuf::from(
                    id.vpath().get_without_slash(),
                )))
            },
        }
    }
}

impl World for DocumentWorld<'_> {
    fn library(&self) -> &LazyHash<Library> { &self.assets.library }

    fn book(&self) -> &LazyHash<FontBook> { self.assets.fonts.book() }

    fn main(&self) -> FileId { self.main }

    fn source(&self, id: FileId) -> std::result::Result<Source, FileError> {
        let path = self.path(id)?;
        self.filesystem
            .read_string_bounded(
                &path,
                grapharch_core::family_limits::TYPST_SOURCE_BYTES as usize,
            )
            .map(|source| Source::new(id, source))
            .map_err(|error| FileError::from_io(error.into(), &path))
    }

    fn file(&self, id: FileId) -> std::result::Result<Bytes, FileError> {
        let path = self.path(id)?;
        self.filesystem
            .read_bounded(
                &path,
                grapharch_core::family_limits::ARTIFACT_BYTES as usize,
            )
            .map(Bytes::new)
            .map_err(|error| FileError::from_io(error.into(), &path))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.assets.fonts.font(index)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> { None }
}

pub async fn compile(
    root: PathBuf,
    assets: Arc<Assets>,
    slots: Arc<tokio::sync::Semaphore>,
) -> Result<Vec<u8>> {
    compile_file(root, "main.typ".into(), assets, slots).await
}

pub async fn compile_file(
    root: PathBuf,
    main: String,
    assets: Arc<Assets>,
    slots: Arc<tokio::sync::Semaphore>,
) -> Result<Vec<u8>> {
    let permit = slots.acquire_owned().await?;
    async_fs_io::with_blocking_fs(move |filesystem| {
        let _permit = permit;
        let _cache = TypstCache;
        let world = DocumentWorld {
            filesystem,
            root,
            assets,
            main: FileId::new(RootedPath::new(
                VirtualRoot::Project,
                VirtualPath::new(&main).map_err(|error| {
                    anyhow::anyhow!("invalid Typst main file {main}: {error}")
                })?,
            )),
        };
        let started = std::time::Instant::now();
        let result = typst::compile::<PagedDocument>(&world);
        let document = result.output.map_err(|diagnostics| {
            anyhow::anyhow!("Typst compilation failed: {diagnostics:?}")
        })?;
        // GraphArch validates an SVG's foreignObject labels against its own
        // allowlist before embedding it (`svg_foreign_object`), so Typst's
        // generic notice about them is not a defect of this document.
        let warnings: Vec<_> = result
            .warnings
            .iter()
            .filter(|warning| {
                warning.message != "image contains foreign object"
            })
            .collect(); // bounded: the compiler's warnings.
        ensure!(
            warnings.is_empty(),
            "Typst compilation warnings: {:?}",
            warnings
        );
        tracing::info!(
            elapsed_ms = started.elapsed().as_millis(),
            pages = document.pages().len(),
            "Typst document laid out"
        );
        let pdf_started = std::time::Instant::now();
        let options = PdfConformance::of(&document)?.options()?;
        let pdf =
            typst_pdf::pdf(&document, &options).map_err(|diagnostics| {
                anyhow::anyhow!("PDF generation failed: {diagnostics:?}")
            })?;
        tracing::info!(
            elapsed_ms = pdf_started.elapsed().as_millis(),
            bytes = pdf.len(),
            "PDF encoded"
        );
        Ok(pdf)
    })
    .await
}

#[cfg(test)]
mod ribbon_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn native_file_callbacks_reject_oversized_artifacts() -> Result<()> {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = directory.path().join("asset.bin");
        let mut file = async_fs_io::AsyncFile::create(&path).await?;
        file.seek(std::io::SeekFrom::Start(
            grapharch_core::family_limits::ARTIFACT_BYTES,
        ))
        .await?;
        file.write_all(b"x").await?;
        file.flush().await?;
        drop(file);
        let root = directory.path().to_owned();
        let assets = Assets::load().await?;
        let rejected = async_fs_io::with_blocking_fs(move |filesystem| {
            let main = FileId::new(RootedPath::new(
                VirtualRoot::Project,
                VirtualPath::new("asset.bin").unwrap(),
            ));
            let world = DocumentWorld { filesystem, root, assets, main };
            Ok::<_, anyhow::Error>(world.file(main).is_err())
        })
        .await?;
        directory.remove().await?;
        assert!(
            rejected,
            "native renderer read an artifact beyond its byte budget"
        );
        Ok(())
    }

    #[tokio::test]
    async fn running_headers_accept_formatted_chapter_titles() -> Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let theme = grapharch_core::theme::catalogue_typst(
            grapharch_core::theme_builtin::Builtin::Specification,
        )
        .await?;
        let source = format!(
            r##"#let ga-accent = rgb("#2b5f9f")
{theme}#let ga-title = "Formatted chapters"
#let ga-publisher = "Example Authority"
#let ga-footer-text = ga-title
#let ga-diagram-note = true
#let ga-ribbon = none
#let ga-unofficial-copy = none
{}
Cover.
#pagebreak()
#let chapter = [#link("https://example.org/")[Linked] and _emphasized_ words]
#assert.eq(ga-heading-text(chapter), "Linked and emphasized words")
= #chapter
Chapter start.
#pagebreak()
Chapter continuation.
"##,
            include_str!("typst/theme.typ")
        );
        async_fs_io::write_bytes(
            root.path().join("main.typ"),
            source.as_bytes(),
        )
        .await?;
        let pdf = compile(
            root.path().to_owned(),
            Assets::load().await?,
            Arc::new(tokio::sync::Semaphore::new(1)),
        )
        .await?;
        assert!(pdf.starts_with(b"%PDF-"));
        root.remove().await?;
        Ok(())
    }

    #[tokio::test]
    #[ignore = "native performance acceptance: run with cargo test --release \
                --lib large_book_running_headers -- --ignored"]
    async fn large_book_running_headers_complete_without_per_page_chapter_scans()
    -> Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let theme = grapharch_core::theme::catalogue_typst(
            grapharch_core::theme_builtin::Builtin::Specification,
        )
        .await?;
        let source = format!(
            "#let ga-accent = rgb(\"#2b5f9f\")\n{theme}#let ga-title = \
             \"Running header scale test\"\n#let ga-publisher = \"Example \
             Authority\"\n#let ga-footer-text = \"Running header scale \
             test\"\n#let ga-diagram-note = true\n#let ga-unofficial-copy = \
             none\n#let ga-ribbon = none\n{}\n#for chapter in range(128) {{ \
             heading(level: 1)[#text(\"Chapter \" + str(chapter))]; for term \
             in range(128) {{ heading(level: 6, numbering: none)[#text(\"Term \
             \" + str(term))]; [A bounded header performance fixture.]; }}; \
             pagebreak() }}",
            include_str!("typst/theme.typ")
        );
        async_fs_io::write_bytes(
            root.path().join("main.typ"),
            source.as_bytes(),
        )
        .await?;
        let assets = Assets::load().await?;
        let pdf = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            compile(
                root.path().to_owned(),
                assets,
                Arc::new(tokio::sync::Semaphore::new(1)),
            ),
        )
        .await
        .map_err(|_| {
            anyhow::anyhow!(
                "running headers must not scan every chapter on every page"
            )
        })??;
        assert!(pdf.starts_with(b"%PDF-"));
        root.remove().await?;
        Ok(())
    }
}
