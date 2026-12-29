//! Read everything that refines a website, before its sources are found.
mod stating;
use {
    super::{
        super::{
            definitions::DefinitionFiles,
            imported::{ImportedPages, ImportedSite, ToolRules},
            overlay::SiteOverlay,
        },
        files::{HintFile, HintFiles, HintPlace},
        inspection::{Inspection, PROCESSOR},
        merge::Merged,
        page::SitePages,
        refining::Refining,
        statement::HintStatement,
        unmatched::UsedFiles,
    },
    crate::app::site_address::SiteAddress,
    anyhow::Result,
    grapharch_collectors_markdown::ImportRefinement,
    grapharch_core::{
        Collector,
        namespace::term,
        site_issue::SiteIssue,
        source_file::SourceRoot,
    },
    oxrdf::{NamedNode, Term},
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// The files that refine a website, and the decisions that a build takes
/// from them before it collects the sources.
#[derive(Default)]
pub(in crate::app::quick_build) struct SiteHints {
    /// The files whose hints are used.
    // bounded: the definitions files of one repository.
    files: Vec<HintFile>,
    /// The definitions in the RDF files outside the conventional places.
    definitions: DefinitionFiles,
    settings:    Option<Box<SiteOverlay>>,
    collects:    bool,
    issues:      Vec<SiteIssue>,
    /// The configuration of another tool that they refine.
    imported:    Option<ImportedSite>,
    /// The properties of the website that they decide.
    // bounded: the statements in use.
    replaced: BTreeSet<NamedNode>,
    /// What they leave out.
    // bounded: the statements in use.
    exclusions: Vec<HintStatement>,
}

impl SiteHints {
    pub(super) async fn read(
        source: &Path,
        names: &SourceRoot,
        own: HintFiles,
        inspection: Inspection,
        output: PathBuf,
        imported: Option<ImportedSite>,
    ) -> Result<Self> {
        let tool = imported.as_ref().map(ImportedSite::rules);
        let refining =
            Refining::of(&inspection.view, &inspection.places).await?;
        let merged = refining
            .merged(
                &inspection.view,
                &inspection.places,
                tool.as_ref(),
            )
            .await?;
        let refined = !refining.nodes.is_empty();
        let settings = inspection.settings(&merged, source).await?;
        let exclusions = settings.exclusions();
        let definitions = own
            .elsewhere(source, exclusions.clone(), output.clone())
            .await?;
        let mut directory = None;
        let pages = match &imported {
            None => {
                SitePages::read(source, names, exclusions, output.clone(), None)
                    .await?
            },
            Some(site) => {
                match site.pages(source, exclusions.clone()).await {
                    None => SitePages::default(),
                    Some(ImportedPages { directory: found, home }) => {
                        let pages = SitePages::read(
                            &found,
                            names,
                            exclusions,
                            output.clone(),
                            home.as_deref(),
                        )
                        .await?;
                        directory = Some(found);
                        pages
                    },
                }
            },
        };
        let named = settings.definitions().to_vec();
        let mut hints = Self {
            files: own.files,
            definitions,
            settings: refined.then(|| Box::new(settings)),
            collects: merged.states(&term("collector")),
            issues: [own.issues, refining.misplaced].concat(),
            imported,
            replaced: merged.replaced(),
            exclusions: merged.exclusions(),
        };
        let found: Vec<HintFile> = hints
            .definitions
            .iter()
            .filter(|file| file.refines)
            .map(|file| (file, named.contains(&file.relative)))
            .filter(|(file, named)| *named || !file.nested)
            .map(|(file, named)| HintFile::found(file, named))
            .chain(pages.homes)
            .collect(); // bounded: the definitions files and home pages.
        if found.is_empty() {
            if let Some(settings) = &hints.settings {
                let issues = hints.unusable(settings, &merged).await?;
                hints.issues.extend(issues);
            }
            hints.keep_used(&merged);
            hints.issues.extend(merged.issues);
        } else {
            hints.add(source, found).await?;
        }
        hints.issues.extend(pages.issues);
        if let (Some(site), Some(pages)) = (&hints.imported, directory) &&
            !hints.exclusions.is_empty()
        {
            let unmatched = UsedFiles::of(source, site, pages, output)
                .await?
                .unmatched(source, site, &hints.exclusions)
                .await?;
            hints.issues.extend(unmatched);
        }
        Ok(hints)
    }

    /// Add the hints of the `found` files. One whose hints are invalid is
    /// left out, unless the project names it.
    async fn add(&mut self, root: &Path, found: Vec<HintFile>) -> Result<()> {
        let mut files = self.files.clone();
        files.extend(found);
        let error = match self.settle(root, &files).await {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        let (own, elsewhere): (Vec<_>, Vec<_>) =
            files.into_iter().partition(|file| {
                matches!(file.place, HintPlace::Own | HintPlace::Named)
            });
        let mut kept = own;
        let mut refused = Vec::new(); // bounded: `elsewhere`.
        self.settle(root, &kept).await?;
        for file in elsewhere {
            kept.push(file);
            if let Err(error) = self.settle(root, &kept).await &&
                let Some(file) = kept.pop()
            {
                refused.push(SiteIssue::UnreadableHints {
                    file:   file.file.name().to_owned(),
                    reason: format!("{error:#}"),
                });
            }
        }
        if refused.is_empty() {
            return Err(error);
        }
        self.settle(root, &kept).await?;
        self.issues.extend(refused);
        Ok(())
    }

    async fn settle(&mut self, root: &Path, files: &[HintFile]) -> Result<()> {
        let inspection = Inspection::of(files).await?;
        let refining =
            Refining::of(&inspection.view, &inspection.places).await?;
        let merged = refining
            .merged(
                &inspection.view,
                &inspection.places,
                self.tool_rules().as_ref(),
            )
            .await?;
        let refined = !refining.nodes.is_empty();
        // The website's graph is validated as a whole, so a stranger's file
        // that is invalid would end the build there.
        if files.iter().any(|file| {
            file.place == HintPlace::Elsewhere &&
                merged.files().any(|used| used == file.file.name())
        }) {
            inspection.view.validate().await?;
        }
        let settings = inspection.settings(&merged, root).await?;
        self.files = files.to_vec();
        self.keep_used(&merged);
        self.collects = merged.states(&term("collector"));
        self.replaced = merged.replaced();
        self.exclusions = merged.exclusions();
        self.issues
            .retain(|issue| matches!(issue, SiteIssue::UnreadableHints { .. }));
        let issues = self.unusable(&settings, &merged).await?;
        self.issues.extend(issues);
        self.settings = refined.then(|| Box::new(settings));
        self.issues.extend(merged.issues);
        self.issues.extend(refining.misplaced);
        if !refining.competing.is_empty() {
            self.issues.push(SiteIssue::CompetingProjects {
                files: refining.competing,
            });
        }
        Ok(())
    }

    /// What is wrong with the values of `settings` themselves.
    // bounded: one edition and the capped exclusions.
    async fn unusable(
        &self,
        settings: &SiteOverlay,
        merged: &Merged,
    ) -> Result<Vec<SiteIssue>> {
        // For the site of another tool, `UsedFiles` finds these.
        let absent = if self.imported.is_some() {
            Default::default()
        } else {
            settings.exclusions().absent().await?
        };
        let selected = self.imported.as_ref().map(|_| term("definitions"));
        let property = term("excludeSourcePath");
        Ok(merged
            .file(&term("edition"))
            .and_then(|file| settings.edition().issue(file))
            .into_iter()
            .chain(
                merged.values(&property).filter_map(|(value, file)| {
                    let Term::Literal(path) = value else {
                        return None;
                    };
                    absent.contains(Path::new(path.value())).then(|| {
                        SiteIssue::absent_exclusion(file, path.value())
                    })
                }),
            )
            .chain(
                selected
                    .iter()
                    .flat_map(|property| merged.values(property))
                    .filter_map(|(value, file)| {
                        let Term::Literal(path) = value else {
                            return None;
                        };
                        (!self.uses_definitions(path.value())).then(|| {
                            SiteIssue::unused_definitions(file, path.value())
                        })
                    }),
            )
            .collect())
    }

    /// Whether the definitions file `path`, relative to the source, says
    /// something about the website.
    fn uses_definitions(&self, path: &str) -> bool {
        self.definitions
            .iter()
            .filter(|definitions| definitions.relative == path)
            .any(|definitions| {
                self.files
                    .iter()
                    .any(|used| used.file.name() == definitions.file.name())
            })
    }

    /// A file elsewhere is collected as definitions only when it refines
    /// the website.
    fn keep_used(&mut self, merged: &Merged) {
        let used: Vec<&str> = merged.files().collect(); // bounded: the files.
        self.files.retain(|file| {
            file.place == HintPlace::Own || used.contains(&file.file.name())
        });
    }

    /// What the tool that configures the website decides.
    fn tool_rules(&self) -> Option<ToolRules> {
        self.imported.as_ref().map(ImportedSite::rules)
    }

    /// What the importer of the website leaves to the hints.
    pub(in crate::app::quick_build) fn refinement(&self) -> ImportRefinement {
        ImportRefinement::new(
            self.replaced.clone(),
            self.settings
                .as_deref()
                .map(SiteOverlay::exclusions)
                .unwrap_or_default(),
        )
    }

    /// Whether `path` only configures the website, so it is no page and no
    /// data of it.
    pub(in crate::app::quick_build) fn claims(&self, path: &Path) -> bool {
        self.files.iter().any(|file| {
            file.file.path() == path &&
                file.place != HintPlace::Page &&
                file.part.is_none()
        })
    }

    /// The decisions that discovery and documentation take.
    pub(in crate::app::quick_build) fn settings(&self) -> Option<&SiteOverlay> {
        self.settings.as_deref()
    }

    pub(in crate::app::quick_build) fn definitions(&self) -> &DefinitionFiles {
        &self.definitions
    }

    /// The files whose specifications the project publishes. A website of
    /// another tool has none.
    pub(in crate::app::quick_build) fn published(&self) -> &[String] {
        match (&self.imported, &self.settings) {
            (None, Some(settings)) => settings.definitions(),
            _ => &[],
        }
    }

    pub(in crate::app::quick_build) fn issues(&self) -> &[SiteIssue] {
        &self.issues
    }

    /// The names of the files whose hints are used.
    pub(in crate::app::quick_build) fn names(&self) -> Vec<String> {
        self.files
            .iter()
            .map(|file| file.file.name().to_owned())
            .collect() // bounded: `self.files`.
    }

    /// The project's own definitions, which are no page and no data.
    pub(in crate::app::quick_build) fn own_paths(&self) -> Vec<PathBuf> {
        self.files
            .iter()
            .filter(|file| file.place == HintPlace::Own)
            .map(|file| file.file.path().to_owned())
            .collect() // bounded: `self.files`.
    }

    /// `issues` of the definitions, without what the hints report already.
    pub(in crate::app::quick_build) fn unreported(
        &self,
        mut issues: Vec<SiteIssue>,
    ) -> Vec<SiteIssue> {
        let competing = |issue: &SiteIssue| {
            matches!(issue, SiteIssue::CompetingProjects { .. })
        };
        if self.issues.iter().any(competing) {
            issues.retain(|issue| !competing(issue));
        }
        issues.retain(|issue| !self.issues.contains(issue));
        issues.retain(|issue| {
            !matches!(issue, SiteIssue::UnreadableHints { file, .. } if
                self.issues.iter().any(|known| {
                    matches!(known, SiteIssue::UnreadableHints { file: known, .. } if known == file)
                }))
        });
        issues
    }

    /// Collect the files whose hints are used, except those that the website
    /// collects as content.
    pub(in crate::app::quick_build) fn collectors(
        &self,
        project: &NamedNode,
        content: &[PathBuf],
    ) -> Result<Vec<Arc<dyn Collector>>> {
        self.collected(content)
            .map(|file| file.collector(project.as_str(), PROCESSOR, None))
            .collect() // bounded: `self.files`.
    }

    fn collected<'a>(
        &'a self,
        content: &'a [PathBuf],
    ) -> impl Iterator<Item = &'a HintFile> {
        self.files.iter().filter(move |file| {
            // The page itself is content, and its frontmatter is not.
            file.place == HintPlace::Page ||
                file.part.is_some() ||
                !content.iter().any(|path| path == file.file.path())
        })
    }

    /// Whether the project's own definitions name collectors, which add to
    /// the sources that a build finds.
    pub(in crate::app::quick_build) fn collects(&self) -> bool { self.collects }

    /// `address`, unless a target states another one that does not count.
    pub(in crate::app::quick_build) fn address<'a>(
        &self,
        address: SiteAddress<'a>,
    ) -> SiteAddress<'a> {
        if self.issues.iter().any(|issue| {
            matches!(issue, SiteIssue::MisplacedWebsiteAddress { .. })
        }) {
            address.of_misplaced()
        } else {
            address
        }
    }
}
