//! Showcases that are built like `grapharch build`, and which commit of
//! their repository they show.
use {
    super::{super::*, *},
    crate::app::quick_build::{BuildOptions, BuildRequest},
    grapharch_core::build_policy::BuildPolicy,
    std::{collections::BTreeMap, fs, path::PathBuf, process::Command},
};

const PROJECT: &str = "urn:example:project";
/// The endings of the files that hold random identifiers.
const RANDOM: [&str; 3] = [".nq", "manifest.yaml", "request.yaml"];

/// A documentation site whose gallery follows a repository on this machine.
struct Fixture(tempfile::TempDir);

impl Fixture {
    fn new() -> Result<Self> {
        let fixture = Self(tempfile::tempdir()?);
        let repository = fixture.repository();
        fs::create_dir_all(repository.join(".grapharch"))?;
        fs::create_dir_all(repository.join("drafts"))?;
        fs::write(
            repository.join("README.md"),
            "# Harbour\n\nSee the [guide](guide.md).\n",
        )?;
        fs::write(
            repository.join("guide.md"),
            "# First guide\n\nText.\n",
        )?;
        fs::write(repository.join("drafts/plan.md"), "# Plan\n")?;
        // Settings that name no pages with ga:contentSource.
        fs::write(
            repository.join(".grapharch/grapharch.ttl"),
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
             .\n<urn:example:overlay> a ga:SiteOverlay ;\n    \
             ga:excludeSourcePath \"drafts\" .\n",
        )?;
        Self::git(&repository, &["init", "-b", "main"])?;
        fixture.commit()?;
        Ok(fixture)
    }

    fn repository(&self) -> PathBuf { self.0.path().join("harbour") }

    fn url(&self) -> Result<String> {
        Ok(url::Url::from_directory_path(self.repository())
            .map_err(|()| anyhow::anyhow!("an absolute path"))?
            .to_string())
    }

    fn git(directory: &Path, arguments: &[&str]) -> Result<String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(directory)
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "user.name=Example"])
            .args(["-c", "user.email=example@example.org"])
            .args(arguments)
            .output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }

    fn commit(&self) -> Result<String> {
        Self::git(&self.repository(), &["add", "--all"])?;
        Self::git(&self.repository(), &["commit", "-m", "A change"])?;
        self.head()
    }

    fn head(&self) -> Result<String> {
        Self::git(&self.repository(), &["rev-parse", "HEAD"])
    }

    /// A commit whose settings cannot be read, so no build of it succeeds.
    fn commit_unreadable_settings(&self) -> Result<String> {
        fs::write(
            self.repository().join(".grapharch/grapharch.ttl"),
            "this is no Turtle\n",
        )?;
        self.commit()
    }

    /// The site, whose showcase shows `fixed` or what it follows.
    fn site(&self, fixed: &str) -> Result<PathBuf> {
        let site = self.0.path().join("site");
        let showcases = site.join(".showcases");
        fs::create_dir_all(&showcases)?;
        fs::write(
            site.join("index.md"),
            "---\ntitle: Home\npermalink: /\ngrapharch:\n  subject: \
             urn:example:home\n---\n# Home\n",
        )?;
        fs::write(
            showcases.join("showcases.ttl"),
            r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:example:project> ga:showcase <urn:example:harbour> .
<urn:example:harbour> a ga:Showcase ; ga:slug "harbour" ; dct:title "Harbour" ;
    dct:description "A repository." ; ga:order 1 ;
    ga:showcaseRunner ga:RepositoryBuildShowcaseRunner ;
    ga:source "harbour.ttl" ; ga:previewPath "site/guide/index.html" .
"#,
        )?;
        fs::write(
            showcases.join("harbour.ttl"),
            format!(
                "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                 .\n<urn:example:harbour> a ga:Showcase ;\n    \
                 ga:gitRepository \"{}\" ; ga:gitRef \"HEAD\" ;\n    \
                 ga:gitCommit \"{fixed}\" .\n",
                self.url()?
            ),
        )?;
        fs::write(
            site.join("project.ttl"),
            r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <urn:example:> .
ex:project a ga:Project ; dct:title "Example" ; ga:scope ex:scope ;
    ga:target ex:site ; ga:showcasesSource ".showcases" .
ex:scope a ga:Scope . ex:profile a ga:Profile .
ex:site a ga:Target ; dct:title "Example" ; ga:scope ex:scope ;
    ga:profile ex:profile ; ga:renderer ga:WebsiteRenderer ;
    ga:destination "site" .
ex:home ga:showcaseGallery true .
"#,
        )?;
        Ok(site)
    }

    async fn verified(
        &self,
        fixed: &str,
        version: ShowcaseVersion,
    ) -> Result<(GalleryReport, tempfile::TempDir)> {
        let output = tempfile::tempdir()?;
        let report = verify(
            Dataset::memory()?.with_network(Network::offline()),
            &self.site(fixed)?.join(".showcases"),
            PROJECT,
            output.path(),
            version,
        )
        .await?;
        Ok((report, output))
    }
}

/// The files beneath `directory`, without those that hold random identifiers.
fn published(directory: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut files = BTreeMap::new();
    let mut directories = vec![directory.to_owned()];
    while let Some(next) = directories.pop() {
        for entry in fs::read_dir(next)? {
            let path = entry?.path();
            if path.is_dir() {
                directories.push(path);
            } else if !RANDOM.iter().any(|name| {
                path.to_str().is_some_and(|path| path.ends_with(name))
            }) {
                files.insert(
                    path.strip_prefix(directory)?.to_owned(),
                    fs::read(&path)?,
                );
            }
        }
    }
    Ok(files)
}

/// The text of a page without the name of its graph, which also holds facts of
/// the clone that no page shows.
fn without_snapshot(page: &[u8]) -> String {
    const SNAPSHOT: &str = "urn:grapharch:snapshot:";
    let page = String::from_utf8_lossy(page);
    let mut parts = page.split(SNAPSHOT);
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        text.push_str(part.trim_start_matches(|c: char| c.is_ascii_hexdigit()));
    }
    text
}

fn guide(output: &Path) -> Result<String> {
    Ok(fs::read_to_string(output.join(
        "artifacts/harbour/site/guide/index.html",
    ))?)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_showcase_has_the_pages_that_grapharch_build_makes() -> Result<()> {
    let fixture = Fixture::new()?;
    let (report, output) = fixture
        .verified(&fixture.head()?, ShowcaseVersion::Fixed)
        .await?;
    report.ensure_success()?;

    let clone = fixture.0.path().join("clone");
    fs::create_dir(&clone)?;
    Fixture::git(&clone, &["clone", &fixture.url()?, "."])?;
    // Which branch is checked out is a fact of the clone, not of the commit.
    Fixture::git(&clone, &["checkout", "--detach"])?;
    let built = tempfile::tempdir()?;
    Box::pin(
        BuildRequest {
            source:  clone,
            output:  Some(built.path().to_owned()),
            options: BuildOptions::offline(),
        }
        .publish(BuildPolicy::Lenient),
    )
    .await?;

    let pages = published(&built.path().join("site"))?;
    assert!(pages.contains_key(Path::new("guide/index.html")));
    assert!(
        !pages.keys().any(|page| page.starts_with("drafts")),
        "the settings of the repository count"
    );
    let shown = published(&output.path().join("artifacts/harbour/site"))?;
    assert_eq!(
        shown.keys().collect::<Vec<_>>(),
        pages.keys().collect::<Vec<_>>()
    );
    for (page, content) in &pages {
        let (shown, content) = (
            without_snapshot(&shown[page]),
            without_snapshot(content),
        );
        let different = shown
            .lines()
            .zip(content.lines())
            .find(|(shown, content)| shown != content);
        assert!(
            shown == content,
            "{}: {different:?}",
            page.display()
        );
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_fixed_commit_is_verified_whatever_the_newest_one_does()
-> Result<()> {
    let fixture = Fixture::new()?;
    let good = fixture.head()?;
    let broken = fixture.commit_unreadable_settings()?;

    let (report, output) =
        fixture.verified(&good, ShowcaseVersion::Fixed).await?;
    report.ensure_success()?;
    assert!(guide(output.path())?.contains("First guide"));

    // The nightly check notices what the newest commit does.
    let (report, _output) =
        fixture.verified(&good, ShowcaseVersion::Newest).await?;
    let error = report.ensure_success().unwrap_err().to_string();
    assert!(
        error.contains(&broken) && error.contains(&fixture.url()?),
        "{error}"
    );

    // A fixed commit that fails is a fault of GraphArch.
    let (report, _output) =
        fixture.verified(&broken, ShowcaseVersion::Fixed).await?;
    assert!(report.ensure_success().is_err());
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn only_showcases_that_follow_a_repository_have_a_newest_version()
-> Result<()> {
    let fixture = Fixture::new()?;
    let head = fixture.head()?;
    let settings = fixture.site(&head)?.join(".showcases/harbour.ttl");
    let text = fs::read_to_string(&settings)?;
    fs::write(
        &settings,
        text.replace("ga:gitRef \"HEAD\" ;", ""),
    )?;
    let (root, stage) = (settings.parent().unwrap(), tempfile::tempdir()?);
    let build = CaseBuild {
        root:    &root.canonicalize()?,
        stage:   stage.path(),
        project: PROJECT,
        network: &Network::offline(),
    };
    let registry = fs::read(root.join("showcases.ttl"))?;
    let cases = || {
        async { super::super::read(&registry, &NamedNode::new(PROJECT)?).await }
    };
    assert!(build.followed(cases().await?).await?.is_empty());
    fs::write(&settings, text)?;
    assert_eq!(build.followed(cases().await?).await?.len(), 1);
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_published_gallery_shows_the_newest_commit_that_can_be_built()
-> Result<()> {
    let fixture = Fixture::new()?;
    let first = fixture.head()?;
    fs::write(
        fixture.repository().join("guide.md"),
        "# Second guide\n\nText.\n",
    )?;
    fixture.commit()?;

    let publish = async |fixed: &str| {
        let output = tempfile::tempdir()?;
        let site = Box::pin(
            BuildRequest {
                source:  fixture.site(fixed)?,
                output:  Some(output.path().to_owned()),
                options: BuildOptions::offline(),
            }
            .publish(BuildPolicy::Lenient),
        )
        .await?;
        let guide =
            fs::read_to_string(output.path().join(
                "site/showcases/artifacts/harbour/site/guide/index.html",
            ))?;
        // The gallery shows a page within the website first, and links to its
        // home as well.
        let shown = fs::read_to_string(
            output.path().join("site/showcase-harbour.html"),
        )?;
        for page in ["site/index.html", "site/guide/index.html"] {
            assert!(
                shown.contains(&format!("artifacts/harbour/{page}")),
                "no link to {page}"
            );
        }
        let warnings: Vec<_> = site
            .issues()
            .into_iter()
            .filter(|issue| issue.code == "showcase-newest-failed")
            .collect();
        anyhow::Ok((guide, warnings))
    };
    let (guide, warnings) = publish(&first).await?;
    assert!(guide.contains("Second guide"));
    assert!(warnings.is_empty(), "{warnings:?}");

    // The documentation is complete, and says what happened.
    let broken = fixture.commit_unreadable_settings()?;
    let (guide, warnings) = publish(&first).await?;
    assert!(guide.contains("First guide"));
    let [warning] = warnings.as_slice() else {
        panic!("one warning, not {warnings:?}")
    };
    assert_eq!(warning.severity, Severity::Warning);
    for part in [&first, &broken, &fixture.url()?] {
        assert!(
            warning.message.contains(part),
            "{}",
            warning.message
        );
    }

    // The documentation has nothing to show when the fixed commit fails too.
    assert!(publish(&broken).await.is_err());
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_showcase_shows_no_showcases() -> Result<()> {
    let error = GalleryMemory::refused()
        .begin(Path::new("."), PROJECT)
        .await
        .err()
        .context("a gallery within a showcase")?;
    assert!(error.to_string().contains("showcases of its own"));
    Ok(())
}
