//! A preview that has been through many edits shows what a build that starts
//! from nothing generates from the same sources.
use {
    super::*,
    std::{borrow::Cow, collections::BTreeMap, fs},
};

#[path = "../../tests/support/harbour.rs"]
mod harbour;

/// The endings of the files that hold random identifiers, which differ
/// between any two builds.
const RANDOM: [&str; 3] = [".nq", "manifest.yaml", "request.yaml"];
/// Where a build records its jobs.
const RECORDS: &str = ".grapharch";

const GALLERY: &str = r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:example:project> ga:showcase <urn:example:mixed> .
<urn:example:mixed> a ga:Showcase ; ga:slug "mixed" ; dct:title "Mixed" ;
    dct:description "A page, a query and an ontology." ; ga:order 1 ;
    ga:showcaseRunner ga:MixedSourcesShowcaseRunner ;
    ga:source "mixed-sources" ; ga:previewPath "website/index.html" .
"#;

/// A preview of sources that change.
struct Edited {
    root:     tempfile::TempDir,
    source:   PathBuf,
    preview:  SourceSite,
    /// Whether the graph holds the archives of showcases. Those have random
    /// identifiers, so the revision of the graph is another in every build.
    archives: bool,
}

impl Edited {
    fn new(definitions: &str) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        harbour::write(&source, definitions)?;
        let source = source.canonicalize()?;
        Ok(Self {
            preview: Self::site(&source),
            root,
            source,
            archives: false,
        })
    }

    fn site(source: &Path) -> SourceSite {
        SourceSite::new(
            source.to_owned(),
            source.join("output"),
            BuildOptions::offline(),
            BuildPolicy::default(),
        )
    }

    /// `content` without what differs between any two builds.
    fn comparable<'a>(&self, content: &'a [u8]) -> Cow<'a, [u8]> {
        const REVISION: &[u8] = b"urn:grapharch:snapshot:";
        const DIGEST: usize = 64;
        let mut kept = Cow::Borrowed(content);
        let mut from = 0;
        while self.archives &&
            let Some(found) = kept[from..]
                .windows(REVISION.len())
                .position(|part| part == REVISION)
        {
            from += found + REVISION.len();
            let end = (from + DIGEST).min(kept.len());
            kept.to_mut()[from..end].fill(b'0');
        }
        kept
    }

    fn write(&self, path: &str, text: &str) -> Result<()> {
        let path = self.source.join(path);
        fs::create_dir_all(path.parent().expect("beneath the sources"))?;
        Ok(fs::write(path, text)?)
    }

    fn replace(&self, path: &str, from: &str, to: &str) -> Result<()> {
        let text = fs::read_to_string(self.source.join(path))?;
        assert!(text.contains(from), "{path} has no {from:?}");
        self.write(path, &text.replace(from, to))
    }

    /// The generated files, or `None` when the build fails.
    async fn build(
        &self,
        site: &SourceSite,
        pdfs: Pdfs,
    ) -> Result<Option<BTreeMap<PathBuf, Vec<u8>>>> {
        // One place for all of them, in case a file names it.
        let output = self.root.path().join("output");
        if output.exists() {
            fs::remove_dir_all(&output)?;
        }
        if let Err(error) = site.build(&output, pdfs).await {
            eprintln!("{error:#}");
            return Ok(None);
        }
        let mut files = BTreeMap::new();
        let mut directories = vec![output.clone()];
        while let Some(directory) = directories.pop() {
            for entry in fs::read_dir(directory)? {
                let path = entry?.path();
                if path.ends_with(RECORDS) {
                    continue;
                }
                if path.is_dir() {
                    directories.push(path);
                } else if !RANDOM
                    .iter()
                    .any(|end| path.to_string_lossy().ends_with(end))
                {
                    files.insert(
                        path.strip_prefix(&output)?.to_owned(),
                        fs::read(&path)?,
                    );
                }
            }
        }
        Ok(Some(files))
    }

    /// Rebuild the preview and compare it with a fresh build. Returns the
    /// text of all pages, or `None` when both fail.
    async fn rebuild(&self, edit: &str) -> Result<Option<String>> {
        self.compare(edit, Pdfs::Deferred).await
    }

    async fn compare(&self, edit: &str, pdfs: Pdfs) -> Result<Option<String>> {
        let kept = self.build(&self.preview, pdfs).await?;
        let fresh = self.build(&Self::site(&self.source), pdfs).await?;
        let (kept, fresh) = match (kept, fresh) {
            (Some(kept), Some(fresh)) => (kept, fresh),
            (None, None) => return Ok(None),
            (kept, _) => {
                bail!(
                    "{edit}: only one build failed: {}",
                    kept.is_none()
                )
            },
        };
        assert!(
            kept.keys().eq(fresh.keys()),
            "{edit}: other files"
        );
        for (path, content) in &kept {
            assert!(
                self.comparable(content) == self.comparable(&fresh[path]),
                "{edit}: {} differs",
                path.display()
            );
        }
        Ok(Some(
            kept.iter()
                .filter(|(path, _)| {
                    path.extension().is_some_and(|end| end == "html")
                })
                .map(|(_, content)| String::from_utf8_lossy(content))
                .collect(),
        ))
    }

    /// As [`Self::rebuild`], for an edit that does not break the site.
    async fn shows(&self, edit: &str) -> Result<String> {
        self.rebuild(edit).await?.context(edit.to_owned())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preview_equals_a_fresh_build_after_every_edit() -> Result<()> {
    let edited = Edited::new(&harbour::contained())?;
    edited.write("parts/tides.md", "Tide tables of spring.\n")?;
    edited.write(
        "guide.md",
        "# Guide\n\nFirst edition.\n\n{% include-markdown \"parts/tides.md\" \
         %}\n",
    )?;
    assert!(edited.shows("first").await?.contains("tables of spring"));
    edited.shows("nothing").await?;

    edited.replace("guide.md", "First edition", "Second edition")?;
    let pages = edited.shows("change a page").await?;
    assert!(pages.contains("Second edition"));
    assert!(!pages.contains("First edition"));

    edited.write("parts/tides.md", "Tide tables of autumn.\n")?;
    let pages = edited.shows("change an included file").await?;
    assert!(pages.contains("tables of autumn"));
    assert!(!pages.contains("tables of spring"));

    edited.write("pilots.md", "# Pilots\n\nCall ahead.\n")?;
    assert!(edited.shows("add a page").await?.contains("Pilots"));

    edited.replace("pilots.md", "# Pilots", "# Harbour pilots")?;
    let pages = edited.shows("change a title in the navigation").await?;
    assert!(pages.contains("Harbour pilots"));
    assert!(!pages.contains(">Pilots<"));

    fs::rename(
        edited.source.join("pilots.md"),
        edited.source.join("tugs.md"),
    )?;
    assert!(edited.shows("rename a page").await?.contains("tugs/"));

    edited.replace(
        "family.ttl",
        "ships are moored",
        "boats are moored",
    )?;
    let pages = edited.shows("change a statement").await?;
    assert!(pages.contains("boats are moored"));
    assert!(!pages.contains("ships are moored"));

    edited.replace(
        "family.ttl",
        "<https://example.org/harbour#Quay> a owl:Class;",
        "<https://example.org/harbour#Pier> a owl:Class; rdfs:label \
         \"Pier\"@en; rdfs:subClassOf <https://example.org/harbour#Quay> \
         .\n<https://example.org/harbour#Quay> a owl:Class;",
    )?;
    assert!(edited.shows("add a subclass").await?.contains("Pier"));

    edited.replace("family.ttl", "subClassOf", "seeAlso")?;
    edited.shows("withdraw what an inference rests on").await?;

    edited.replace(
        "grapharch.ttl",
        "\"Harbour specification\"",
        "\"Port specification\"",
    )?;
    let pages = edited.shows("change the configuration").await?;
    assert!(pages.contains("Port specification"));
    assert!(!pages.contains("Harbour specification"));

    fs::remove_file(edited.source.join("tugs.md"))?;
    let pages = edited.shows("delete a page").await?;
    assert!(!pages.contains("Harbour pilots"));

    let definitions = fs::read_to_string(edited.source.join("grapharch.ttl"))?;
    edited.write("grapharch.ttl", "<urn:example:project> a ")?;
    assert!(edited.rebuild("break the configuration").await?.is_none());
    edited.write("grapharch.ttl", &definitions)?;
    edited.shows("repair the configuration").await?;

    edited
        .compare("with PDFs", Pdfs::Compiled)
        .await?
        .context("a build with PDFs")?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preview_with_showcases_equals_a_fresh_build() -> Result<()> {
    let mut edited = Edited::new(&harbour::hosted())?;
    edited.archives = true;
    let examples =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/mixed-sources");
    for entry in fs::read_dir(examples)? {
        let entry = entry?;
        edited.write(
            &format!(
                "../examples/mixed-sources/{}",
                entry.file_name().to_string_lossy()
            ),
            &fs::read_to_string(entry.path())?,
        )?;
    }
    edited.write("../examples/showcases.ttl", GALLERY)?;
    edited.write(
        "showcases.md",
        "---\ntitle: Showcases\ngrapharch:\n  showcase_gallery: \
         true\n---\n\n# Showcases\n",
    )?;
    edited.replace(
        "grapharch.ttl",
        "dct:title \"Harbour\";",
        "dct:title \"Harbour\"; ga:showcasesSource \"../examples\";",
    )?;
    assert!(edited.shows("first").await?.contains(">Mixed<"));

    edited.replace("guide.md", "First edition", "Second edition")?;
    edited.shows("change a page beside the showcases").await?;

    edited.replace(
        "../examples/showcases.ttl",
        "\"Mixed\"",
        "\"Assorted\"",
    )?;
    let pages = edited.shows("change the title of a showcase").await?;
    assert!(pages.contains(">Assorted<"));

    let page = "../examples/mixed-sources/introduction.md";
    let text = fs::read_to_string(edited.source.join(page))?;
    edited.write(page, &format!("{text}\nWritten afterwards.\n"))?;
    let pages = edited.shows("change a source of a showcase").await?;
    assert!(pages.contains("Written afterwards"));

    fs::remove_file(edited.source.join(page))?;
    edited.rebuild("delete a source of a showcase").await?;
    edited.write(page, &text)?;
    edited.shows("restore it").await?;

    edited.replace(
        "grapharch.ttl",
        " ga:showcasesSource \"../examples\";",
        "",
    )?;
    let pages = edited.shows("withdraw the showcases").await?;
    assert!(!pages.contains(">Assorted<"));
    Ok(())
}
