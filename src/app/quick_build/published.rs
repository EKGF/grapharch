//! What a build published and what it could not.
use {
    super::{
        definitions::RevisionReport,
        overview::Overview,
        targets::{DeclaredTarget, FailedTarget},
    },
    crate::registry::renderers::Publication,
    anyhow::{Result, bail, ensure},
    grapharch_core::{
        build_policy::Verdict,
        diagnostics::Diagnostic,
        issue_listing::{IssueChange, IssueListing},
    },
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
    /// The title of what was published.
    name:                 String,
    /// Where the build wrote its quality-issues report. A preview moves the
    /// file before it prints the path.
    report:               Option<PathBuf>,
    // bounded: each specification publication's issue budget.
    specification_issues: Vec<Diagnostic>,
    /// The files whose hints refined it.
    // bounded: the definitions files of one repository.
    hints: Vec<String>,
    /// The versions of its specifications that are not published.
    revisions:            RevisionReport,
}

impl PublishedTarget {
    pub(super) fn inferred(
        publication: Box<Publication>,
        name: String,
        specification_issues: Vec<Diagnostic>,
        hints: Vec<String>,
        revisions: RevisionReport,
    ) -> Self {
        Self {
            hints,
            target: None,
            hosted: Vec::new(),
            report: publication.quality_report(),
            publication,
            name,
            specification_issues,
            revisions,
        }
    }

    pub(super) fn declared(
        target: DeclaredTarget,
        hosted: Vec<DeclaredTarget>,
        publication: Box<Publication>,
        name: String,
    ) -> Self {
        Self {
            target: Some(target),
            hosted,
            report: publication.quality_report(),
            publication,
            name,
            specification_issues: Vec::new(),
            hints: Vec::new(),
            revisions: RevisionReport::default(),
        }
    }

    pub(super) fn publication(&self) -> &Publication { &self.publication }

    pub(super) fn publication_mut(&mut self) -> &mut Publication {
        &mut self.publication
    }

    fn issues(&self) -> impl Iterator<Item = &Diagnostic> {
        self.specification_issues
            .iter()
            .chain(&self.publication.manifest.diagnostics)
    }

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

    /// The issues of every publication.
    // bounded: each publication's issue budget.
    pub(crate) fn issues(&self) -> Vec<Diagnostic> {
        self.published
            .iter()
            .flat_map(PublishedTarget::issues)
            .cloned()
            .collect()
    }

    /// The publications, each with its title.
    pub(crate) fn into_publications(self) -> Vec<(String, Publication)> {
        self.published
            .into_iter()
            .map(|published| (published.name, *published.publication))
            .collect() // bounded: as `published`.
    }

    /// Print the issues as `listing` says, the total with the report path,
    /// and every target that was not built; fail when there is such a target
    /// or the build's policy says so.
    pub(crate) fn conclude(&self, listing: IssueListing) -> Result<()> {
        self.report(listing, None, Path::to_owned)
    }

    /// [`Self::conclude`] for a preview. After the first build it prints
    /// what changed since `before`, the issues of the last one. `place` tells
    /// where a file is that was built elsewhere.
    pub(crate) fn report(
        &self,
        listing: IssueListing,
        before: Option<&[Diagnostic]>,
        place: impl Fn(&Path) -> PathBuf,
    ) -> Result<()> {
        // One build has one policy.
        let policy = self
            .published
            .first()
            .map(|published| published.publication.manifest.policy)
            .unwrap_or_default();
        for published in &self.published {
            if before.is_none() && !published.hints.is_empty() {
                eprintln!(
                    "The website uses the hints in {}",
                    published.hints.join(", ")
                );
            }
        }
        let issues = self.issues();
        let listed = listing.of(&issues, policy.threshold());
        match before {
            None => eprint!("{listed}"),
            Some(before) => {
                eprint!(
                    "{}",
                    IssueChange::between(before, &issues)
                        .text(listing, policy.threshold())
                )
            },
        }
        let verdict = policy.verdict(&issues);
        let report = |published: &PublishedTarget| {
            published.report.as_deref().map(&place)
        };
        let single = match self.published.as_slice() {
            [published] => report(published),
            _ => None,
        };
        eprintln!(
            "{}{}",
            verdict.summary(single.as_deref()),
            if before.is_none() { listed.hint() } else { "" }
        );
        if self.published.len() > 1 {
            for published in &self.published {
                let verdict = policy.verdict(published.issues());
                if let Some(title) = published.title() &&
                    verdict != Verdict::Clean
                {
                    eprintln!(
                        "  {title}: {}",
                        verdict.summary(report(published).as_deref())
                    );
                }
            }
        }
        for published in &self.published {
            for omitted in &published.revisions.omitted {
                eprintln!("note: {omitted}");
            }
            for unread in &published.revisions.unread {
                eprintln!("error: {unread}");
            }
        }
        for failed in &self.failed {
            eprintln!("error: {}", failed.message());
        }
        self.ensure_complete()?;
        listed.ensure_passed(verdict)
    }

    /// Why each target that was not built failed, if any did.
    pub(crate) fn failures(&self) -> Option<String> {
        let failures: Vec<_> =
            self.failed.iter().map(FailedTarget::message).collect(); // bounded: the declared targets.
        (!failures.is_empty()).then(|| failures.join("\n"))
    }

    /// Fail when something that belongs to the build is missing.
    pub(crate) fn ensure_complete(&self) -> Result<()> {
        if !self.failed.is_empty() {
            bail!(
                "{} of {} targets could not be built",
                self.failed.len(),
                self.failed.len() + self.delivered().len()
            )
        }
        let missing: Vec<&str> = self
            .published
            .iter()
            .flat_map(|published| &published.revisions.unread)
            .map(|unread| unread.missing.as_str())
            .collect(); // bounded: the unread revisions.
        ensure!(
            missing.is_empty(),
            "the build failed because it could not read {}. Everything else \
             was written, but deploying it would remove what is missing from \
             the website",
            missing.join(", ")
        );
        Ok(())
    }
}
