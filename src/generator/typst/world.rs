//! Native Typst world borrowed only inside the SDK filesystem job.
use {
    super::markdown::MarkdownToTypstConverter,
    chrono::{DateTime, Datelike, FixedOffset, Local, Utc},
    std::{
        path::{Path, PathBuf},
        sync::OnceLock,
    },
    tracing::info,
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
    typst_kit::fonts::{FontStore, embedded, system},
    typst_layout::PagedDocument,
    typst_pdf::PdfOptions,
};
/// The current date and time.
enum Now {
    /// The date and time if the environment `SOURCE_DATE_EPOCH` is set.
    /// Used for reproducible builds.
    #[allow(dead_code)]
    Fixed(DateTime<Utc>),
    /// The current date and time if the time is not externally fixed.
    System(OnceLock<DateTime<Utc>>),
}

pub(super) struct TypstWorld<'fs> {
    pub(super) filesystem:         &'fs async_fs_io::BlockingFs,
    pub(super) output_dir:         PathBuf,
    pdf_output:                    PathBuf,
    /// Discovered fonts, their metadata and lazily loaded font data.
    fonts:                         FontStore,
    library:                       LazyHash<Library>,
    /// The current date and time
    #[allow(dead_code)]
    now:                           Now,
    pub(super) markdown_converter: MarkdownToTypstConverter,
}

impl<'fs> TypstWorld<'fs> {
    pub(super) fn new(
        filesystem: &'fs async_fs_io::BlockingFs,
        output_dir: PathBuf,
        pdf_output: PathBuf,
    ) -> Self {
        Self {
            filesystem,
            output_dir,
            pdf_output,
            fonts: Self::fonts(),
            library: LazyHash::new(Library::default()),
            now: Now::System(OnceLock::new()),
            markdown_converter: MarkdownToTypstConverter::new(),
        }
    }

    /// Typst's embedded fonts followed by the installed system fonts.
    fn fonts() -> FontStore {
        let mut fonts = FontStore::new();
        fonts.extend(embedded());
        fonts.extend(system());
        fonts
    }

    pub(super) fn compile_to_pdf(&self) -> anyhow::Result<()> {
        use super::error::diagnostics_into_anyhow;

        info!(
            "Starting Typst compilation from directory: {}",
            self.output_dir.display()
        );

        for entry in self.filesystem.read_dir(&self.output_dir)? {
            info!("  {}", entry?.path().display());
        }

        let result = typst::compile::<PagedDocument>(self);
        let document = match result.output {
            Ok(doc) => doc,
            Err(err) => {
                info!("Compilation failed with errors: {:?}", err);
                return Err(diagnostics_into_anyhow(err));
            },
        };

        // Handle warnings
        for warning in result.warnings {
            info!("Typst warning: {:?}", warning);
        }

        info!("Compilation successful, generating PDF");
        let pdf_data = typst_pdf::pdf(&document, &PdfOptions::default())
            .map_err(|e| anyhow::anyhow!("Failed to generate PDF: {:?}", e))?;

        info!("Writing PDF to {}", self.pdf_output.display());
        self.write(&self.pdf_output, pdf_data)?;
        info!(
            "Successfully compiled Typst files to PDF at {}",
            self.pdf_output.display()
        );
        Ok(())
    }
}

impl World for TypstWorld<'_> {
    fn library(&self) -> &LazyHash<Library> { &self.library }

    fn book(&self) -> &LazyHash<FontBook> { self.fonts.book() }

    fn main(&self) -> FileId {
        FileId::new(RootedPath::new(
            VirtualRoot::Project,
            VirtualPath::new("main.typ").expect("main.typ is a valid path"),
        ))
    }

    fn source(&self, id: FileId) -> Result<Source, FileError> {
        let vpath = id.vpath();
        let path = vpath.realize(&self.output_dir)?;

        info!(
            "Typst requesting source file: {:?} (resolved to {})",
            vpath,
            path.display()
        );

        self.filesystem
            .read_string_bounded(
                &path,
                crate::publication::limits::TYPST_SOURCE_BYTES as usize,
            )
            .map(|content| {
                info!(
                    "Successfully read source file: {} ({} bytes)",
                    path.display(),
                    content.len()
                );
                Source::new(id, content)
            })
            .map_err(|err| {
                info!(
                    "Failed to read source file: {} ({})",
                    path.display(),
                    err
                );
                FileError::from_io(err.into(), &path)
            })
    }

    fn file(&self, id: FileId) -> Result<Bytes, FileError> {
        let vpath = id.vpath();
        let path = vpath.realize(&self.output_dir)?;

        info!(
            "Typst requesting file: {:?} (resolved to {})",
            vpath,
            path.display()
        );

        self.filesystem
            .read_bounded(
                &path,
                crate::publication::limits::ARTIFACT_BYTES as usize,
            )
            .map(|bytes| {
                info!(
                    "Successfully read file: {} ({} bytes)",
                    path.display(),
                    bytes.len()
                );
                Bytes::new(bytes.into_boxed_slice())
            })
            .map_err(|err| {
                info!(
                    "Failed to read file: {} ({})",
                    path.display(),
                    err
                );
                FileError::from_io(err.into(), &path)
            })
    }

    /// Try to access the font with the given index in the font book.
    fn font(&self, index: usize) -> Option<Font> { self.fonts.font(index) }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        let now = match &self.now {
            Now::Fixed(time) => time,
            Now::System(time) => time.get_or_init(Utc::now),
        };

        // The time with the specified UTC offset, or within the local time
        // zone.
        let with_offset = match offset {
            None => now.with_timezone(&Local).fixed_offset(),
            Some(offset) => {
                let seconds = offset.seconds().trunc();
                if !seconds.is_finite() ||
                    seconds < f64::from(i32::MIN) ||
                    seconds > f64::from(i32::MAX)
                {
                    return None;
                }
                // The whole-second offset was checked to fit in an i32.
                let seconds = seconds as i32;
                now.with_timezone(&FixedOffset::east_opt(seconds)?)
            },
        };

        Datetime::from_ymd(
            with_offset.year(),
            with_offset.month().try_into().ok()?,
            with_offset.day().try_into().ok()?,
        )
    }
}

impl std::fmt::Debug for TypstWorld<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TypstGenerator")
            .field("output_dir", &self.output_dir)
            .field("pdf_output", &self.pdf_output)
            .finish()
    }
}

impl TypstWorld<'_> {
    pub(super) fn write(
        &self,
        path: impl AsRef<Path>,
        bytes: impl AsRef<[u8]>,
    ) -> anyhow::Result<()> {
        self.filesystem.write_bytes(path, bytes.as_ref())?;
        Ok(())
    }
}
