//! Which sources a discovery keeps when it finds more than it may select.
//! The choice depends on the paths and contents alone, so every run and
//! platform makes the same one.
use {
    super::{budget::SourceBudget, left_out::LeftOutSources},
    anyhow::Result,
    async_trait::async_trait,
    std::path::{Path, PathBuf},
};

/// The sources without which there is no website, such as the definitions of
/// its publications. A discovery never leaves them out.
#[async_trait]
pub trait SiteDefinitions: Send + Sync {
    /// Whether the file at `path` defines the website. Only asked when there
    /// are more sources than a discovery selects.
    async fn contains(&self, path: &Path) -> Result<bool>;
}

/// The definitions are collected on their own, not by this discovery.
pub(super) struct Elsewhere;

#[async_trait]
impl SiteDefinitions for Elsewhere {
    async fn contains(&self, _: &Path) -> Result<bool> { Ok(false) }
}

/// Every source is needed: the sources are checked as one whole.
pub struct EverySource;

#[async_trait]
impl SiteDefinitions for EverySource {
    async fn contains(&self, _: &Path) -> Result<bool> { Ok(true) }
}

/// What a discovery selected.
#[derive(Debug)]
pub struct SourceSelection {
    /// The selected files, sorted.
    // bounded: the source budget.
    pub files: Vec<PathBuf>,
    /// The files beyond the source budget.
    pub left_out: Option<LeftOutSources>,
}

/// One file that a discovery found.
pub(super) struct Candidate {
    pub(super) path:     PathBuf,
    /// The path beneath the root, with `/` separators.
    pub(super) relative: String,
    /// Whether explicit navigation names the file.
    pub(super) named:    bool,
}

/// How much a website needs a source.
enum Need {
    Definition,
    /// A file of the root folder, such as the home page or the licence.
    Root,
    Other,
}

/// The files selected so far, given in path order.
pub(super) struct Selecting<'a> {
    budget:      SourceBudget,
    root:        &'a str,
    definitions: &'a dyn SiteDefinitions,
    /// The selected files, while no file is left out.
    // bounded: the source budget, for all four together.
    all: Vec<Candidate>,
    /// The selected files by need, once files are left out.
    defining:    Vec<Candidate>,
    root_files:  Vec<Candidate>,
    others:      Vec<Candidate>,
    left_out:    Option<LeftOutSources>,
}

impl<'a> Selecting<'a> {
    pub(super) fn new(
        budget: SourceBudget,
        root: &'a str,
        definitions: &'a dyn SiteDefinitions,
    ) -> Self {
        Self {
            budget,
            root,
            definitions,
            all: Vec::new(),
            defining: Vec::new(),
            root_files: Vec::new(),
            others: Vec::new(),
            left_out: None,
        }
    }

    pub(super) async fn offer(&mut self, candidate: Candidate) -> Result<()> {
        if self.left_out.is_none() {
            if self.all.len() < self.budget.sources() {
                self.all.push(candidate);
                return Ok(());
            }
            self.left_out = Some(LeftOutSources::new(self.budget));
            for selected in std::mem::take(&mut self.all) {
                self.sort_in(selected).await?;
            }
        }
        self.sort_in(candidate).await?;
        self.make_room()
    }

    async fn need(&self, candidate: &Candidate) -> Result<Need> {
        Ok(
            if candidate.named ||
                self.definitions.contains(&candidate.path).await?
            {
                Need::Definition
            } else if candidate.relative.contains('/') {
                Need::Other
            } else {
                Need::Root
            },
        )
    }

    async fn sort_in(&mut self, candidate: Candidate) -> Result<()> {
        match self.need(&candidate).await? {
            Need::Definition => self.defining.push(candidate),
            Need::Root => self.root_files.push(candidate),
            Need::Other => self.others.push(candidate),
        }
        Ok(())
    }

    /// Leave out the last of the least needed files beyond the budget.
    fn make_room(&mut self) -> Result<()> {
        while self.defining.len() + self.root_files.len() + self.others.len() >
            self.budget.sources()
        {
            let Some(last) =
                self.others.pop().or_else(|| self.root_files.pop())
            else {
                return Err(self.budget.exceeded(self.root));
            };
            if let Some(left_out) = &mut self.left_out {
                left_out.add(&last.relative);
            }
        }
        Ok(())
    }

    pub(super) fn finish(self) -> SourceSelection {
        let mut files: Vec<PathBuf> = self
            .all
            .into_iter()
            .chain(self.defining)
            .chain(self.root_files)
            .chain(self.others)
            .map(|candidate| candidate.path)
            .collect(); // bounded: the source budget.
        files.sort();
        SourceSelection { files, left_out: self.left_out }
    }
}
