//! An offline Typst world containing only one authored file, pinned packages,
//! and embedded fonts.
use {
    anyhow::{Context, Result, ensure},
    sha2::{Digest, Sha256},
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    },
    tokio::io::AsyncReadExt,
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

const PACKAGES: [(&str, &str); 3] = [
    ("fletcher", "0.6.0"),
    ("cetz", "0.5.3"),
    ("oxifmt", "1.0.0"),
];
const MAX_PACKAGE_BYTES: usize = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 256;

pub(super) struct Assets {
    files:                 BTreeMap<PathBuf, Bytes>,
    library:               LazyHash<Library>,
    fonts:                 FontStore,
    pub(super) provenance: String,
}

impl Assets {
    pub(super) async fn load(
        root: Option<&Path>,
        font_root: Option<&Path>,
    ) -> Result<Self> {
        let mut files = BTreeMap::new(); // bounded: MAX_ENTRIES and MAX_PACKAGE_BYTES.
        let mut count = 0;
        let mut remaining = MAX_PACKAGE_BYTES;
        if let Some(root) = root {
            let root = async_fs_io::canonicalize(root)
                .await
                .context("resolve GRAPHARCH_TYPST_PACKAGES")?;
            for (package, version) in PACKAGES {
                let key = Path::new("preview").join(package).join(version);
                let path = root.join(&key);
                ensure!(
                    async_fs_io::canonicalize(&path).await.with_context(
                        || {
                            format!(
                                "install @preview/{package}:{version} in \
                                 GRAPHARCH_TYPST_PACKAGES"
                            )
                        }
                    )? == path,
                    "Typst package path cannot contain symlinks: {}",
                    path.display()
                );
                let mut pending = vec![key]; // bounded: MAX_ENTRIES.
                while let Some(directory) = pending.pop() {
                    let mut listing = async_fs_io::DirectoryReader::open(
                        root.join(directory),
                    )
                    .await?;
                    while let Some(entry) = listing.next().await? {
                        count += 1;
                        ensure!(
                            count <= MAX_ENTRIES,
                            "Typst packages exceed entry budget"
                        );
                        let path = entry.path().to_owned();
                        let key = path.strip_prefix(&root)?.to_owned();
                        let kind = entry.kind();
                        if matches!(
                            kind,
                            async_fs_io::DirectoryEntryKind::Directory
                        ) {
                            pending.push(key);
                            continue;
                        }
                        ensure!(
                            matches!(
                                kind,
                                async_fs_io::DirectoryEntryKind::File
                            ),
                            "Typst package contains a non-regular entry: {}",
                            path.display()
                        );
                        let mut bytes = Vec::new(); // bounded: remaining bytes plus overflow sentinel.
                        async_fs_io::AsyncFile::open(&path)
                            .await?
                            .take((remaining + 1) as u64)
                            .read_to_end(&mut bytes)
                            .await?;
                        ensure!(
                            bytes.len() <= remaining,
                            "Typst packages exceed 4 MiB"
                        );
                        remaining -= bytes.len();
                        files.insert(key, Bytes::new(bytes));
                    }
                }
            }
        }
        let mut digest = Sha256::new();
        for (path, bytes) in &files {
            let path =
                path.to_str().context("Typst package path must be UTF-8")?;
            digest.update((path.len() as u64).to_be_bytes());
            digest.update(path.as_bytes());
            digest.update((bytes.len() as u64).to_be_bytes());
            digest.update(bytes.as_slice());
        }
        let mut fonts = FontStore::new();
        if let Some(root) = font_root {
            super::fonts::load(root, &mut fonts, &mut digest).await?;
        }
        let roboto = include_bytes!(
            "../../../renderers/engine/website/brand/roboto.ttf"
        );
        digest.update(b"grapharch-bundled-roboto-v1");
        digest.update(Sha256::digest(roboto));
        for font in Font::iter(Bytes::new(roboto.as_slice())) {
            let info = font.info().clone();
            fonts.push((font, info));
        }
        fonts.extend(embedded());
        Ok(Self {
            files,
            library: LazyHash::new(Library::default()),
            fonts,
            provenance: format!(
                "Typst 0.15.1; Fletcher 0.6.0; CeTZ 0.5.3; oxifmt 1.0.0; \
                 packages and fonts sha256:{}",
                hex::encode(digest.finalize())
            ),
        })
    }
}

struct DiagramWorld<'a> {
    assets: &'a Assets,
    main:   Source,
    inputs: &'a BTreeMap<String, String>,
}

impl World for DiagramWorld<'_> {
    fn library(&self) -> &LazyHash<Library> { &self.assets.library }

    fn book(&self) -> &LazyHash<FontBook> { self.assets.fonts.book() }

    fn main(&self) -> FileId { self.main.id() }

    fn font(&self, index: usize) -> Option<Font> {
        self.assets.fonts.font(index)
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> { None }

    fn source(&self, id: FileId) -> std::result::Result<Source, FileError> {
        if id == self.main() {
            return Ok(self.main.clone());
        }
        if matches!(id.root(), VirtualRoot::Project) {
            let path = id.vpath().get_without_slash();
            let input = self
                .inputs
                .get(path)
                .ok_or_else(|| FileError::NotFound(path.into()))?;
            return Ok(Source::new(id, input.clone()));
        }
        let bytes = self.file(id)?;
        let text = std::str::from_utf8(bytes.as_slice())
            .map_err(|_| FileError::InvalidUtf8)?;
        Ok(Source::new(id, text.to_owned()))
    }

    fn file(&self, id: FileId) -> std::result::Result<Bytes, FileError> {
        let VirtualRoot::Package(package) = id.root() else {
            return Err(FileError::AccessDenied);
        };
        let base = Path::new(package.namespace.as_str())
            .join(package.name.as_str())
            .join(package.version.to_string());
        let path = id.vpath().realize(&base)?;
        let bytes = self
            .assets
            .files
            .get(&path)
            .ok_or(FileError::NotFound(path))?;
        Ok(bytes.clone())
    }
}

pub(super) fn svg(
    assets: &Assets,
    path: &str,
    code: &str,
    inputs: &BTreeMap<String, String>,
) -> Result<Vec<u8>> {
    // Keep diagrams tightly cropped with a small inset. Authors can customize
    // the page with Typst page settings, but must produce a single page.
    let code =
        format!("#set page(width: auto, height: auto, margin: 5pt)\n{code}");
    let id = FileId::new(RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new(path)?,
    ));
    let world = DiagramWorld { assets, main: Source::new(id, code), inputs };
    let result = typst::compile::<PagedDocument>(&world);
    let document = result.output.map_err(|diagnostics| {
        let messages = diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>();
        anyhow::anyhow!(
            "Typst compilation failed (package imports require \
             GRAPHARCH_TYPST_PACKAGES): {}",
            messages.join("; ")
        )
    })?;
    ensure!(
        result.warnings.is_empty(),
        "Typst compilation warnings: {:?}",
        result.warnings
    );
    let [page] = document.pages() else {
        anyhow::bail!("Fletcher source must produce exactly one page");
    };
    Ok(typst_svg::svg(page, &typst_svg::SvgOptions::default()).into_bytes())
}
