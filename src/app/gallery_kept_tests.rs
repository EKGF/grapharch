use {
    super::{super::Gallery, *},
    grapharch_core::{dataset::Dataset, file_identity::testing::graph_writer},
    std::{collections::BTreeMap, fs},
};

const PROJECT: &str = "urn:grapharch:docs";
/// The endings of the files that hold random identifiers.
const RANDOM: [&str; 3] = ["documentation.nq", "manifest.yaml", "request.yaml"];

/// A gallery of one showcase that reads a page, a query and an ontology.
struct Fixture(tempfile::TempDir);

impl Fixture {
    fn new() -> Result<Self> {
        let root = tempfile::tempdir()?;
        let mixed = root.path().join("mixed-sources");
        fs::create_dir(&mixed)?;
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        for entry in fs::read_dir(examples.join("mixed-sources"))? {
            let entry = entry?;
            fs::copy(entry.path(), mixed.join(entry.file_name()))?;
        }
        fs::write(
            root.path().join("showcases.ttl"),
            r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:grapharch:docs> ga:showcase <urn:mixed> .
<urn:mixed> a ga:Showcase ; ga:slug "mixed" ; dct:title "Mixed" ;
    dct:description "A page, a query and an ontology." ; ga:order 1 ;
    ga:showcaseRunner ga:MixedSourcesShowcaseRunner ;
    ga:source "mixed-sources" ; ga:previewPath "website/index.html" .
"#,
        )?;
        Ok(Self(root))
    }

    fn page(&self) -> PathBuf {
        self.0.path().join("mixed-sources/introduction.md")
    }

    async fn showcases(
        &self,
        memory: &GalleryMemory,
    ) -> Result<Arc<Showcases>> {
        let root = async_fs_io::canonicalize(self.0.path()).await?;
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            graph_writer(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let build = memory.begin(&root, PROJECT).await?;
        let gallery = Gallery::read(&root, &dataset, &writer, PROJECT).await?;
        drop(writer);
        worker.await??;
        build.showcases(gallery.cases, dataset.network()).await
    }
}

/// The published files, without those that hold random identifiers.
fn published(showcases: &Showcases) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let stage = showcases._stage.as_ref().expect("an own stage").path();
    let mut files = BTreeMap::new();
    let mut directories = vec![stage.to_owned()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory)? {
            let path = entry?.path();
            if path.is_dir() {
                directories.push(path);
            } else if !RANDOM.iter().any(|name| {
                path.to_str().is_some_and(|path| path.ends_with(name))
            }) {
                files.insert(
                    path.strip_prefix(stage)?.to_owned(),
                    fs::read(&path)?,
                );
            }
        }
    }
    assert!(!files.is_empty());
    Ok(files)
}

#[tokio::test(flavor = "multi_thread")]
async fn showcases_are_kept_until_one_of_their_sources_changes() -> Result<()> {
    let fixture = Fixture::new()?;
    let memory = GalleryMemory::preview();
    let first = fixture.showcases(&memory).await?;
    assert!(first.succeeded(), "{:?}", first.reports);
    let second = fixture.showcases(&memory).await?;
    assert!(Arc::ptr_eq(&first, &second), "nothing changed");
    let fresh = fixture.showcases(&GalleryMemory::default()).await?;
    assert_eq!(published(&second)?, published(&fresh)?);

    let original = fs::read_to_string(fixture.page())?;
    fs::write(
        fixture.page(),
        format!("{original}\nA later sentence.\n"),
    )?;
    let changed = fixture.showcases(&memory).await?;
    let fresh = fixture.showcases(&GalleryMemory::default()).await?;
    assert_eq!(published(&changed)?, published(&fresh)?);
    assert_ne!(published(&changed)?, published(&first)?);

    // A showcase that fails is reported by every build until it is repaired.
    let definitions = fixture.0.path().join("mixed-sources/project.ttl");
    let content = fs::read_to_string(&definitions)?;
    fs::remove_file(&definitions)?;
    for _ in 0..2 {
        assert!(!fixture.showcases(&memory).await?.succeeded());
    }
    fs::write(&definitions, content)?;
    let repaired = fixture.showcases(&memory).await?;
    assert_eq!(published(&repaired)?, published(&fresh)?);
    Ok(())
}
