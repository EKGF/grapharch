//! What a build published and what it could not.
use {
    super::{
        overview::Overview,
        targets::{DeclaredTarget, FailedTarget},
    },
    crate::registry::renderers::Publication,
    anyhow::{Result, bail},
    grapharch_core::diagnostics::Diagnostic,
    oxrdf::NamedNode,
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    },
};

/// The entry document of every HTML publication.
pub(super) const ENTRY: &str = "index.html";

/// One complete publication and the issues its build found.
pub(super) struct PublishedTarget {
    /// The declared target; `None` for the inferred website.
    target:               Option<DeclaredTarget>,
    /// Declared targets published within this one.
    // bounded: the declared targets.
    hosted: Vec<DeclaredTarget>,
    publication:          Box<Publication>,
    // bounded: each specification publication's issue budget.
    specification_issues: Vec<Diagnostic>,
}

impl PublishedTarget {
    pub(super) fn inferred(
        publication: Box<Publication>,
        specification_issues: Vec<Diagnostic>,
    ) -> Self {
        Self {
            target: None,
            hosted: Vec::new(),
            publication,
            specification_issues,
        }
    }

    pub(super) fn declared(
        target: DeclaredTarget,
        hosted: Vec<DeclaredTarget>,
        publication: Box<Publication>,
    ) -> Self {
        Self {
            target: Some(target),
            hosted,
            publication,
            specification_issues: Vec::new(),
        }
    }

    pub(super) fn publication(&self) -> &Publication { &self.publication }

    pub(super) fn title(&self) -> Option<String> {
        self.target.as_ref().map(DeclaredTarget::title)
    }
}

/// Everything one build published, with one place to start reading.
pub(crate) struct BuiltSite {
    home:      PathBuf,
    // bounded: the inferred website or the declared targets.
    published: Vec<PublishedTarget>,
    // bounded: the declared targets.
    failed:    Vec<FailedTarget>,
}

impl BuiltSite {
    /// Find where the publications start: the one that all others are
    /// published beneath, else an overview of them at the output root. A
    /// target that was not built counts, so its next success moves nothing.
    pub(super) async fn complete(
        output: &Path,
        published: Vec<PublishedTarget>,
        failed: Vec<FailedTarget>,
    ) -> Result<Self> {
        let output = async_fs_io::canonicalize(output).await?;
        for target in &published {
            let home = &target.publication.directory;
            if published
                .iter()
                .all(|other| other.publication.directory.starts_with(home)) &&
                failed
                    .iter()
                    .all(|other| output.join(&other.place).starts_with(home)) &&
                async_fs_io::try_exists(home.join(ENTRY)).await?
            {
                return Ok(Self { home: home.clone(), published, failed });
            }
        }
        Overview::of(&output, &published, &failed)
            .await?
            .write()
            .await?;
        Ok(Self { home: output, published, failed })
    }

    /// The directory whose `index.html` leads to every publication.
    pub(crate) fn home(&self) -> &Path { &self.home }

    /// The declared targets that were published.
    pub(crate) fn delivered(&self) -> BTreeSet<NamedNode> {
        self.published
            .iter()
            .flat_map(|published| {
                published.target.iter().chain(&published.hosted)
            })
            .map(|target| target.iri.clone())
            .collect() // bounded: the declared targets.
    }

    /// Why one of `targets` was not built, if so.
    pub(crate) fn failure_among(
        &self,
        targets: &BTreeSet<NamedNode>,
    ) -> Option<String> {
        self.failed
            .iter()
            .find(|failed| targets.contains(&failed.target.iri))
            .map(FailedTarget::message)
    }

    /// Report every issue and every target that was not built; fail when
    /// there is such a target or the build's policy says so.
    pub(crate) fn conclude(&self) -> Result<()> {
        self.conclude_as(Path::to_owned)
    }

    /// [`Self::conclude`] for a build whose files move: `place` tells where a
    /// file of it will be.
    pub(crate) fn conclude_as(
        &self,
        place: impl Fn(&Path) -> PathBuf,
    ) -> Result<()> {
        let mut verdict = Ok(());
        for published in &self.published {
            if self.published.len() > 1 &&
                let Some(title) = published.title()
            {
                eprintln!("{title}:");
            }
            // Every publication is reported; the first failure is the error.
            verdict = verdict.and(
                published
                    .publication
                    .conclude_with(&published.specification_issues, &place),
            );
        }
        for failed in &self.failed {
            eprintln!("error: {}", failed.message());
        }
        if !self.failed.is_empty() {
            bail!(
                "{} of {} targets could not be built",
                self.failed.len(),
                self.failed.len() + self.delivered().len()
            )
        }
        verdict
    }
}
