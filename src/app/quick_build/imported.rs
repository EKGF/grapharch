//! A website that another tool configures: MkDocs, mdBook or Docusaurus. Its
//! configuration is what the website has where no hint says otherwise.
use {
    super::{
        discover::{self, Inventory},
        hints::{Publication, SiteHints},
        overlay::SiteOverlay,
    },
    anyhow::Result,
    grapharch_collectors_git::git::RepositoryOrigin,
    grapharch_collectors_markdown::{
        ImportRefinement,
        mdbook::MdBook,
        mkdocs::MkDocs,
    },
    grapharch_core::{
        Collector,
        collect_all,
        dataset::Dataset,
        site_issue::{IssueRecorder, SiteIssue},
        source_discovery::{discovery, exclusions::SourceExclusions},
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::NamedNode,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// The tool that configures an imported website.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImportedTool {
    MkDocs,
    MdBook,
    Docusaurus,
}

/// The configuration of a website that GraphArch imports.
#[derive(Clone, Debug)]
pub(super) struct ImportedSite {
    pub(super) tool: ImportedTool,
    path:            PathBuf,
}

/// What a website whose RDF files have pages, but no settings, doesn't use.
const PLAIN_RDF_PAGES: [&str; 3] =
    ["maxReferenceSubjects", "pdfGranularity", "pdfTermBound"];

/// What a website without pages of RDF files doesn't use.
const NO_RDF_PAGES: [&str; 4] = [
    "filePermalink",
    "maxReferenceSubjects",
    "pdfGranularity",
    "pdfTermBound",
];

/// What another tool decides about its website.
#[derive(Clone, Debug)]
pub(super) struct ToolRules {
    /// Which files are pages.
    pub(super) content: String,
    /// The settings of the RDF reference that its website doesn't use.
    pub(super) unused:  &'static [&'static str],
    /// Why it doesn't use them.
    pub(super) reason:  String,
}

/// The pages of an imported website.
pub(super) struct ImportedPages {
    pub(super) directory: PathBuf,
    /// The home page, relative to the directory, when the tool names one.
    pub(super) home:      Option<String>,
}

impl ImportedTool {
    /// The setting that names the directory of the pages.
    fn content_setting(self) -> &'static str {
        match self {
            Self::MkDocs => "docs_dir",
            Self::MdBook => "src",
            Self::Docusaurus => "the directory docs/",
        }
    }
}

impl ImportedSite {
    /// The configuration that GraphArch imports from the directory `source`,
    /// in the order in which a build looks for one.
    pub(super) async fn of(source: &Path) -> Result<Option<Self>> {
        if !async_fs_io::metadata(source).await?.is_dir() {
            return Ok(None);
        }
        for (names, tool) in [
            (discover::MKDOCS.as_slice(), ImportedTool::MkDocs),
            (discover::MDBOOK.as_slice(), ImportedTool::MdBook),
            (
                discover::DOCUSAURUS.as_slice(),
                ImportedTool::Docusaurus,
            ),
        ] {
            for name in names {
                let path = source.join(name);
                if async_fs_io::try_exists(&path).await? {
                    return Ok(Some(Self { tool, path }));
                }
            }
        }
        Ok(None)
    }

    /// What the tool decides, and which settings its website doesn't use.
    pub(super) fn rules(&self) -> ToolRules {
        let file = self.path.file_name().unwrap_or_default().to_string_lossy();
        let (unused, reason) = match self.tool {
            ImportedTool::Docusaurus => {
                (
                    NO_RDF_PAGES.as_slice(),
                    format!(
                        "{file} makes this a Docusaurus site, which has no \
                         pages of RDF files"
                    ),
                )
            },
            ImportedTool::MkDocs | ImportedTool::MdBook => {
                (
                    PLAIN_RDF_PAGES.as_slice(),
                    format!(
                        "GraphArch doesn't use it for a website that {file} \
                         configures"
                    ),
                )
            },
        };
        ToolRules { content: self.content_rule(), unused, reason }
    }

    /// What decides which files are pages, as a message names it.
    pub(super) fn content_rule(&self) -> String {
        let file = self.path.file_name().unwrap_or_default().to_string_lossy();
        match self.tool {
            ImportedTool::Docusaurus => {
                format!(
                    "the pages of this website are those in docs/, because \
                     {file} makes it a Docusaurus site"
                )
            },
            tool => {
                format!(
                    "{} in {file} decides which files are pages of this \
                     website",
                    tool.content_setting()
                )
            },
        }
    }

    /// The pages in `source`, without those that `exclusions` leave out. A
    /// configuration that cannot be read has none; its import says why.
    pub(super) async fn pages(
        &self,
        source: &Path,
        exclusions: SourceExclusions,
    ) -> Option<ImportedPages> {
        let (directory, home) = match self.tool {
            ImportedTool::MkDocs => {
                (MkDocs::content(&self.path).await.ok()?, None)
            },
            ImportedTool::MdBook => {
                let book = MdBook::content(
                    source,
                    &self.path,
                    &ImportRefinement::new(Default::default(), exclusions),
                )
                .await
                .ok()?;
                (book.directory, book.home)
            },
            ImportedTool::Docusaurus => ("docs".to_owned(), None),
        };
        Some(ImportedPages {
            directory: discovery::directory(source, &directory).await.ok()?,
            home,
        })
    }
}

/// The import of a website, ready to be collected.
pub(super) struct WebsiteImport {
    pub(super) path:            PathBuf,
    pub(super) project:         NamedNode,
    pub(super) target:          NamedNode,
    profile:                    NamedNode,
    /// The theme of the import, when the tool can have one.
    theme:                      Option<NamedNode>,
    pub(super) collector:       Arc<dyn Collector>,
    pub(super) mkdocs_metadata: bool,
}

impl WebsiteImport {
    /// The one of the configuration in `inventory`, without what `hints`
    /// replace.
    pub(super) async fn of(
        inventory: &Inventory,
        origin: &RepositoryOrigin,
        hints: &SiteHints,
    ) -> Result<Option<Self>> {
        let source =
            |path: &Path| origin.file(inventory.names.file(path).name());
        Ok(if let Some(path) = &inventory.mkdocs {
            let import = MkDocs::new(&inventory.root, path, source(path))
                .await?
                .refined_by(hints.refinement());
            Some(Self {
                path:            path.clone(),
                project:         import.project.clone(),
                target:          import.target.clone(),
                profile:         import.profile.clone(),
                theme:           Some(MkDocs::theme(&import.project)),
                collector:       Arc::new(import),
                mkdocs_metadata: true,
            })
        } else if let Some(path) = &inventory.mdbook {
            let import = MdBook::new(&inventory.root, path, source(path))
                .await?
                .refined_by(hints.refinement());
            Some(Self {
                path:            path.clone(),
                project:         import.project.clone(),
                target:          import.target.clone(),
                profile:         import.profile.clone(),
                theme:           None,
                collector:       Arc::new(import),
                mkdocs_metadata: false,
            })
        } else {
            None
        })
    }

    pub(super) fn hints<'a>(
        &'a self,
        hints: &'a SiteHints,
    ) -> ImportedHints<'a> {
        ImportedHints {
            hints,
            profile: &self.profile,
            theme: self.theme.as_ref(),
        }
    }
}

/// The hints about a website that an importer describes.
#[derive(Clone, Copy)]
pub(crate) struct ImportedHints<'a> {
    pub(super) hints:   &'a SiteHints,
    pub(super) profile: &'a NamedNode,
    /// The theme that the import gives the website, when it has one.
    pub(super) theme:   Option<&'a NamedNode>,
}

impl ImportedHints<'_> {
    /// What the hints leave out of the website.
    pub(crate) fn exclusions(&self) -> SourceExclusions {
        self.hints
            .settings()
            .map(SiteOverlay::exclusions)
            .unwrap_or_default()
    }

    /// Whether the file at `path` only configures the website.
    pub(crate) fn claims(&self, path: &Path) -> bool { self.hints.claims(path) }

    /// Collect the hints and state them about the website `target` of
    /// `project`, which the import described. Without hints, the graph is
    /// that of the import.
    pub(crate) async fn state(
        &self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        target: &NamedNode,
    ) -> Result<()> {
        let collectors = self.hints.collectors(project, &[])?;
        if !collectors.is_empty() {
            collect_all(collectors, writer, 4).await?;
            let view = RevisionView::new(
                dataset.clone(),
                dataset.snapshot_collected_for(project.as_str()).await?,
            );
            self.hints
                .refine(
                    &view,
                    writer,
                    Publication { project, target, profile: self.profile },
                    &[],
                    Some(self),
                )
                .await?;
        }
        let issues: Vec<_> = self
            .hints
            .issues()
            .iter()
            .map(|issue| {
                let about = issue.declaration().unwrap_or(target);
                (issue.clone(), about.clone())
            })
            .collect(); // bounded: the issues of the hints.
        if issues.is_empty() {
            return Ok(());
        }
        SiteIssue::record(
            IssueRecorder::Hints,
            &issues,
            dataset,
            writer,
            project.as_str(),
        )
        .await
    }
}
