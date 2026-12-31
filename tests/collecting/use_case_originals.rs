//! Every file in the directory tree of a use case is kept byte for byte in
//! the documentation graph, whatever its kind, and comes back identical
//! after the source tree is gone. Hidden, `_`-prefixed and ignored files are
//! never kept, a file above the size of one file is left out and reported,
//! and what the pages show of the recognised files does not change.
use {
    crate::site_fixture::texts,
    anyhow::{Result, ensure},
    grapharch_core::{
        dataset::Dataset,
        namespace::term,
        original_file::{MAX_FILE_BYTES, OriginalFiles, Retained},
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    scraper::Html,
    serde::Deserialize,
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    },
    tokio::process::Command,
};

/// A use case, written on Windows.
const USE_CASE: &str = "@prefix uc: <https://ekgf.org/ontology/use-case#> \
                        .\r\n@prefix rdfs: \
                        <http://www.w3.org/2000/01/rdf-schema#> .\r\n@prefix \
                        ex: <https://example.org/harbour/> .\r\n\r\nex:Berths \
                        a uc:UseCase ;\r\n    rdfs:label \"Berths\"@en ;\r\n    \
                        rdfs:comment \"Plan the berths of the \
                        harbour.\"@en .\r\n";
const README: &str = "# Berths\r\n\r\nNotes on the berths.\r\n";
const CSV: &[u8] = b"berth;length\r\nA1;120\r\nA2;95\r\n";
/// The start of a workbook: a ZIP archive, which is no text.
const XLSX: &[u8] = b"PK\x03\x04\x14\x00\x06\x00\x08\x00\x00\x00!\x00\xb5U0#\xf4\x00\x00\x00L\x02\x00\x00\x13\x00\x08\x02[Content_Types].xml \xa2\x04\x02(\xa0\x00\x02\xff\xfe\r\n\x00";
/// A picture of one transparent pixel.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d,
    0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00,
    0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];
/// No PDFs and diagrams: these tests are about what is collected.
const OVERLAY: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                       .\n<urn:example:overlay> a ga:SiteOverlay ;\n    \
                       ga:disableRenderer ga:OwlClassDiagramRenderer, \
                       ga:TypstRenderer .\n";

#[derive(Deserialize)]
struct Publication {
    input_revision: String,
}

/// The files of a tree of use cases that every build of it reads.
fn recognised() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "index.md",
            b"# Harbour\n\nThe harbour.\n".to_vec(),
        ),
        (".grapharch/project.ttl", OVERLAY.into()),
        ("berths/use-case.ttl", USE_CASE.into()),
        ("berths/README.md", README.into()),
        ("berths/samples/quay.png", PNG.to_vec()),
    ]
}

/// The files that no collector reads: only a package can use them.
fn unrecognised() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("berths/minutes.docx", XLSX.to_vec()),
        ("berths/samples/deep/recording.bin", vec![
            0, 1, 2, 0xff, 0xfe,
        ]),
    ]
}

/// `text` without the identifiers that GraphArch computes from everything
/// it collected, which are 64 hexadecimal digits each.
fn without_computed_identifiers(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut digits = String::new();
    for letter in text.chars() {
        if letter.is_ascii_hexdigit() && !letter.is_ascii_uppercase() {
            digits.push(letter);
            continue;
        }
        kept.push_str(if digits.len() == 64 { "…" } else { &digits });
        digits.clear();
        kept.push(letter);
    }
    kept.push_str(if digits.len() == 64 { "…" } else { &digits });
    kept
}

struct Built {
    root: tempfile::TempDir,
}

impl Built {
    /// Build `files` as a website, after `prepare` has added to the source.
    async fn new(
        files: &[(&str, Vec<u8>)],
        prepare: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        for (path, bytes) in files {
            let path = source.join(path);
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, bytes)?;
        }
        prepare(&source)?;
        let before = Self::tree(&source)?;
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(&source)
            .arg("--output")
            .arg(root.path().join("output"))
            .output()
            .await?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        // GraphArch only reads a repository.
        assert_eq!(before, Self::tree(&source)?);
        Ok(Self { root })
    }

    fn output(&self) -> PathBuf { self.root.path().join("output") }

    /// Every file beneath `directory`, with its size.
    fn tree(directory: &Path) -> Result<BTreeMap<PathBuf, u64>> {
        let mut files = BTreeMap::new();
        let mut waiting = vec![directory.to_owned()];
        while let Some(directory) = waiting.pop() {
            for entry in std::fs::read_dir(directory)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    waiting.push(entry.path());
                } else {
                    files.insert(entry.path(), entry.metadata()?.len());
                }
            }
        }
        Ok(files)
    }

    /// The pages of the website, by their path in it, without the
    /// identifiers computed from what was collected.
    fn pages(&self) -> Result<BTreeMap<PathBuf, String>> {
        let site = self.output().join("site");
        Self::tree(&site)?
            .into_keys()
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "html")
            })
            .map(|path| {
                Ok((
                    path.strip_prefix(&site)?.to_owned(),
                    without_computed_identifiers(&std::fs::read_to_string(
                        &path,
                    )?),
                ))
            })
            .collect()
    }

    /// The exported graph, restored without the source tree, at the revision
    /// that the website was rendered from.
    async fn restored(&self) -> Result<RevisionView> {
        std::fs::remove_dir_all(self.root.path().join("source"))?;
        let publication: Publication = grapharch_yaml::from_str(
            &std::fs::read_to_string(self.output().join("site/manifest.yaml"))?,
        )?;
        let graph = Dataset::memory()?;
        graph.import(self.output().join("documentation.nq")).await?;
        Ok(RevisionView::new(
            graph,
            NamedNode::new(publication.input_revision)?,
        ))
    }

    /// The issues of `code` in the quality report.
    fn issues(&self, code: &str) -> Vec<String> {
        let report = self.output().join("site/quality-issues.html");
        if !report.exists() {
            return Vec::new();
        }
        let report = std::fs::read_to_string(report).unwrap();
        texts(
            &Html::parse_document(&report),
            &format!("#quality-{code} li.quality-issue"),
        )
    }
}

/// What the restored graph has of each file, by its path.
async fn kept(view: &RevisionView) -> Result<BTreeMap<String, Retained>> {
    let mut files = OriginalFiles::read(view).await?;
    let mut kept = BTreeMap::new();
    while let Some(file) = files.next().await? {
        ensure!(
            kept.insert(file.path.clone(), file.retained).is_none(),
            "{} is kept twice",
            file.path
        );
    }
    Ok(kept)
}

#[tokio::test]
async fn csv_xlsx_png_and_windows_line_endings_come_back_identical()
-> Result<()> {
    let mut files = recognised();
    files.extend(unrecognised());
    files.push(("berths/capacity.xlsx", XLSX.to_vec()));
    files.push(("berths/samples/berths.csv", CSV.to_vec()));
    // A file outside the tree of the use case belongs to no use case.
    files.push(("elsewhere/ledger.xlsx", XLSX.to_vec()));
    let built = Built::new(&files, |_| Ok(())).await?;
    let view = built.restored().await?;
    let kept = kept(&view).await?;
    let expected: Vec<_> = files
        .iter()
        .filter(|(path, _)| path.starts_with("berths/"))
        .collect();
    assert_eq!(
        kept.keys().map(String::as_str).collect::<Vec<_>>(),
        {
            let mut paths: Vec<_> =
                expected.iter().map(|(path, _)| *path).collect();
            paths.sort_unstable();
            paths
        }
    );
    for (path, bytes) in expected {
        let Retained::Kept(content) = &kept[*path] else {
            panic!("{path} is kept")
        };
        let mut restored = Vec::new();
        content.write_to(&view, &mut restored).await?;
        assert_eq!(&restored, bytes, "{path}");
        assert_eq!(content.size, bytes.len() as u64, "{path}");
    }
    assert!(built.issues("original-file-too-large").is_empty());
    Ok(())
}

#[tokio::test]
async fn hidden_underscored_and_ignored_files_are_never_kept() -> Result<()> {
    let mut files = recognised();
    files.extend([
        ("berths/capacity.xlsx", XLSX.to_vec()),
        ("berths/.secret.xlsx", XLSX.to_vec()),
        ("berths/.hidden/capacity.xlsx", XLSX.to_vec()),
        ("berths/_draft.xlsx", XLSX.to_vec()),
        ("berths/_drafts/capacity.xlsx", XLSX.to_vec()),
        ("berths/ignored.xlsx", XLSX.to_vec()),
        ("berths/build/capacity.xlsx", XLSX.to_vec()),
        ("berths/excluded.xlsx", XLSX.to_vec()),
        (
            ".gitignore",
            b"ignored.xlsx\nberths/build/\n".to_vec(),
        ),
        (".grapharchignore", b"excluded.xlsx\n".to_vec()),
    ]);
    let built = Built::new(&files, |_| Ok(())).await?;
    let kept = kept(&built.restored().await?).await?;
    assert_eq!(
        kept.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "berths/README.md",
            "berths/capacity.xlsx",
            "berths/samples/quay.png",
            "berths/use-case.ttl",
        ]
    );
    Ok(())
}

#[tokio::test]
async fn a_file_above_the_limit_is_left_out_and_reported() -> Result<()> {
    let mut files = recognised();
    files.extend(unrecognised());
    let built = Built::new(&files, |source| {
        std::fs::File::create(source.join("berths/recording.bin"))?
            .set_len(MAX_FILE_BYTES + 1)?;
        Ok(())
    })
    .await?;
    let issues = built.issues("original-file-too-large");
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(
        issues[0].contains("berths/recording.bin has 16777217 bytes") &&
            issues[0].contains("16 MiB"),
        "{issues:?}"
    );
    let kept = kept(&built.restored().await?).await?;
    assert_eq!(kept["berths/recording.bin"], Retained::LeftOut {
        size: MAX_FILE_BYTES + 1,
    });
    assert!(matches!(
        kept["berths/minutes.docx"],
        Retained::Kept(_)
    ));
    Ok(())
}

#[tokio::test]
async fn what_is_read_from_recognised_files_does_not_change() -> Result<()> {
    let mut with = recognised();
    with.extend(unrecognised());
    let with = Built::new(&with, |_| Ok(())).await?;
    let without = Built::new(&recognised(), |_| Ok(())).await?;
    // The files that only a package uses change no page.
    assert_eq!(with.pages()?, without.pages()?);
    // The text of the page still has its line endings normalised.
    let view = with.restored().await?;
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT ?text WHERE {{ {} }}",
            view.pattern(
                &format!("?file {} ?text", term("documentText")),
                0
            )
        ))
        .await?;
    let mut texts = Vec::new();
    while let Some(row) = rows.next().await? {
        let Term::Literal(text) = &row["text"] else {
            panic!("the text of a document is a literal")
        };
        texts.push(text.value().to_owned());
    }
    assert_eq!(texts, [README.replace("\r\n", "\n")]);
    Ok(())
}

#[tokio::test]
async fn a_repository_without_use_cases_keeps_no_file() -> Result<()> {
    let built = Built::new(
        &[
            (
                "index.md",
                b"# Harbour\n\nThe harbour.\n".to_vec(),
            ),
            (".grapharch/project.ttl", OVERLAY.into()),
            ("data/capacity.xlsx", XLSX.to_vec()),
            ("data/berths.csv", CSV.to_vec()),
        ],
        |_| Ok(()),
    )
    .await?;
    assert!(kept(&built.restored().await?).await?.is_empty());
    Ok(())
}
