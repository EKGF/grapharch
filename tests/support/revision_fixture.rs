//! An exact-revision fixture: the example's content tree in a content
//! repository, and its publication definitions in a separate controlling
//! checkout, as an orchestrator would supply them.
// Several test crates include this fixture; each uses a subset of it.
#![allow(dead_code)]
use {
    super::family_repository,
    anyhow::Result,
    grapharch::{
        app::{
            revision_build::{
                RevisionInputs,
                TargetSelection,
                {self},
            },
            showcases,
        },
        registry::renderers::{Publication, Publisher},
    },
    grapharch_collectors_git::git::{
        CommittedDefinitions,
        {self},
    },
    grapharch_core::{
        dataset::Dataset,
        publication_url::PublicationUrl,
        resolved_plan::ResolvedPlan,
    },
    std::path::{Path, PathBuf},
};

/// Project defined by the example's definitions.
pub const PROJECT: &str = "urn:dprod-showcase:project";
/// Definitions path within the controlling checkout.
pub const DEFINITIONS: &str = "publication/definitions.ttl";
/// Deployment base supplied by the test orchestrator, never by definitions.
pub const PUBLICATION_URL: &str = "https://example.org/dprod/spec/develop/";

pub struct RevisionFixture {
    root:                   tempfile::TempDir,
    pub repository:         String,
    pub commit:             String,
    pub definitions_commit: String,
}

impl RevisionFixture {
    /// Pin `example`'s `content/` tree and its `definitions.ttl` in two
    /// separate repositories.
    pub fn new(example: &Path) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let (repository, commit) = family_repository::bare_copy(
            &example.join("content"),
            &root.path().join("content"),
        )?;
        let controlling = root.path().join("controlling");
        std::fs::create_dir_all(controlling.join("publication"))?;
        std::fs::copy(
            example.join("definitions.ttl"),
            controlling.join(DEFINITIONS),
        )?;
        family_repository::git(&controlling, &["init", "-b", "main"])?;
        // The engine compares the checkout with the committed blob. Commit
        // the written bytes unchanged, even where Git converts line endings
        // by default, such as on Windows.
        family_repository::git(&controlling, &[
            "config",
            "core.autocrlf",
            "false",
        ])?;
        family_repository::git(&controlling, &["add", "--all"])?;
        family_repository::git(&controlling, &[
            "commit",
            "-m",
            "Controlling definitions",
        ])?;
        let definitions_commit =
            family_repository::git(&controlling, &["rev-parse", "HEAD"])?;
        Ok(Self { root, repository, commit, definitions_commit })
    }

    /// Working checkout of the content repository.
    pub fn content(&self) -> PathBuf {
        self.root.path().join("content/checkout")
    }

    /// Working checkout of the controlling repository.
    pub fn controlling(&self) -> PathBuf {
        self.root.path().join("controlling")
    }

    /// Definitions file in the controlling checkout.
    pub fn definitions(&self) -> PathBuf {
        self.controlling().join(DEFINITIONS)
    }

    /// Bare transport cache shared by the builds.
    pub fn cache(&self) -> PathBuf { self.root.path().join("cache") }

    /// Edit one content file and pin the edit as the designated commit.
    pub fn edit_content(
        &mut self,
        path: &str,
        edit: impl FnOnce(String) -> Result<String>,
    ) -> Result<()> {
        let file = self.content().join(path);
        let text = if file.exists() {
            std::fs::read_to_string(&file)?
        } else {
            String::new()
        };
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&file, edit(text)?)?;
        let checkout = self.content();
        family_repository::git(&checkout, &["add", "--all"])?;
        family_repository::git(&checkout, &["commit", "-m", "Edit content"])?;
        self.commit =
            family_repository::git(&checkout, &["rev-parse", "HEAD"])?;
        family_repository::git(&checkout, &[
            "push",
            &self.repository,
            "HEAD:refs/heads/main",
        ])?;
        Ok(())
    }

    /// Edit the definitions and pin the edit as the controlling commit.
    pub fn edit_definitions(
        &mut self,
        edit: impl FnOnce(String) -> Result<String>,
    ) -> Result<()> {
        let file = self.definitions();
        std::fs::write(&file, edit(std::fs::read_to_string(&file)?)?)?;
        let checkout = self.controlling();
        family_repository::git(&checkout, &["add", "--all"])?;
        family_repository::git(&checkout, &[
            "commit",
            "-m",
            "Edit definitions",
        ])?;
        self.definitions_commit =
            family_repository::git(&checkout, &["rev-parse", "HEAD"])?;
        Ok(())
    }

    /// Configure an exact-revision showcase at `path`: the controlling commit
    /// joins the content repository, as a controlling branch would.
    pub fn showcase(&self, path: &Path) -> Result<()> {
        family_repository::git(&self.controlling(), &[
            "push",
            &self.repository,
            "HEAD:refs/heads/publication",
        ])?;
        std::fs::write(
            path,
            format!(
                "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                 .\n<urn:grapharch:showcase:dprod> a ga:Showcase ; \
                 ga:gitRepository \"{}\" ; ga:gitCommit \"{}\" ; \
                 ga:definitionsCommit \"{}\" ; ga:definitionsPath \
                 \"{DEFINITIONS}\" ; ga:showcaseProject <{PROJECT}> ; \
                 ga:allTargets true .\n",
                self.repository, self.commit, self.definitions_commit
            ),
        )?;
        Ok(())
    }

    /// Delete both repositories and the transport cache.
    pub fn close(self) -> Result<()> {
        self.root.close()?;
        Ok(())
    }

    /// Collect and plan through the library, as a gallery runner does.
    pub async fn collect(
        &self,
        targets: TargetSelection,
    ) -> Result<(Dataset, Vec<ResolvedPlan>)> {
        self.collect_at(targets, PUBLICATION_URL).await
    }

    /// Collect and plan through the library for one deployment base.
    pub async fn collect_at(
        &self,
        targets: TargetSelection,
        publication_url: &str,
    ) -> Result<(Dataset, Vec<ResolvedPlan>)> {
        let content = git::remote_documentation(
            &grapharch_core::network::Network::online(),
            &self.repository,
            &self.commit,
            &self.cache(),
            PROJECT,
        )
        .await?;
        let definitions = CommittedDefinitions::checkout(
            &self.definitions(),
            &self.definitions_commit,
            PROJECT,
        )
        .await?;
        revision_build::collect(RevisionInputs {
            content,
            definitions,
            project: oxrdf::NamedNode::new(PROJECT)?,
            targets,
            places: Vec::new(),
            publication_url: PublicationUrl::try_new(publication_url)?,
            edition: Some(grapharch_core::pdf_name::Edition::Default),
            network: grapharch_core::network::Network::online(),
        })
        .await
    }

    /// Publish `targets` in `output`, from the exported documentation graph
    /// alone.
    pub async fn build(
        &self,
        output: &Path,
        targets: TargetSelection,
    ) -> Result<Vec<Publication>> {
        let (dataset, plans) = self.collect(targets).await?;
        std::fs::create_dir_all(output)?;
        let output = output.canonicalize()?;
        let graph = output.join("documentation.nq");
        dataset.export(graph.clone()).await?;
        drop(dataset);
        let restored = Dataset::memory()?;
        restored.import(graph).await?;
        let publisher = Publisher::new(restored)
            .with_edition(grapharch_core::pdf_name::Edition::Default);
        showcases::publish(&publisher, &plans, &output).await
    }
}

/// Select `targets` by their IRIs.
pub fn select(targets: &[&str]) -> Result<TargetSelection> {
    TargetSelection::targets(
        targets
            .iter()
            .map(|target| Ok(oxrdf::NamedNode::new(*target)?))
            .collect::<Result<_>>()?,
    )
}

/// The message of a build that must fail.
pub fn failure<T>(built: Result<T>) -> String {
    format!(
        "{:#}",
        built.err().expect("the build was expected to fail")
    )
}
