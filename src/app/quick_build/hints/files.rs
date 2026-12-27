//! The files that hints are read from.
use {
    super::{
        super::{
            definitions::{DefinitionFile, DefinitionFiles, FileContent},
            discover,
        },
        page::SitePage,
        statement::Places,
    },
    anyhow::{Context, Result, bail, ensure},
    grapharch_collector_support::source_part::{Configuration, SourcePart},
    grapharch_collectors_markdown::SiteFrontmatter,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        site_issue::SiteIssue,
        source_discovery::exclusions::SourceExclusions,
        source_file::{SourceFile, SourceRoot},
        source_walk::{GRAPHARCH_DIRECTORY, SourceWalk},
    },
    oxrdf::NamedNode,
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// Whose statements a file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::app::quick_build) enum HintPlace {
    /// A conventional place of the project's own definitions.
    Own,
    /// A file that the project's own definitions name.
    Named,
    /// Any other RDF file, which may be a copy of somebody else's.
    Elsewhere,
    /// The frontmatter of the home page, which RDF takes precedence over.
    Page,
}

/// One RDF file that may state something about the website.
#[derive(Clone, Debug)]
pub(in crate::app::quick_build) struct HintFile {
    pub(in crate::app::quick_build) file:  SourceFile,
    pub(in crate::app::quick_build) place: HintPlace,
    /// The statements of a page.
    pub(super) site:                       Option<SiteFrontmatter>,
    /// The part of the file that is configuration, when the website
    /// publishes the rest of it.
    pub(super) part:                       Option<Configuration>,
}

/// The files of one source directory that may hold hints.
#[derive(Debug, Default)]
pub(super) struct HintFiles {
    // bounded: the definitions files of one repository.
    pub(super) files:  Vec<HintFile>,
    pub(super) issues: Vec<SiteIssue>,
}

impl HintFiles {
    /// The files at the conventional places of `source`: every RDF file in
    /// `.grapharch/`, and `grapharch.ttl` or `project.ttl` beside it. One
    /// without a statement, such as the file of examples that GraphArch
    /// creates, holds no hints. One that cannot be read is an error.
    pub(super) async fn own(source: &Path, names: &SourceRoot) -> Result<Self> {
        let mut found = Self::default();
        for path in Self::conventional(source).await? {
            let file = names.file(&path);
            match FileContent::of(&file).await? {
                FileContent::Nothing => {},
                FileContent::Unreadable(reason) => {
                    // It may declare targets, and the inferred website would
                    // be published instead of them.
                    bail!(
                        "{} configures this build and cannot be read: {reason}",
                        file.name()
                    )
                },
                FileContent::Statements | FileContent::Definitions(_) => {
                    found.files.push(HintFile {
                        file,
                        place: HintPlace::Own,
                        site: None,
                        part: None,
                    });
                },
            }
        }
        Ok(found)
    }

    async fn conventional(source: &Path) -> Result<Vec<PathBuf>> {
        let mut paths = Vec::new(); // bounded: the source budget.
        let directory = source.join(GRAPHARCH_DIRECTORY);
        if async_fs_io::try_exists(&directory).await? {
            let output = directory.join("output");
            paths = SourceWalk::new(&directory, discover::rdf)
                .skipping(output)
                .select()
                .await?
                .files;
        }
        for name in discover::CONFIGURATION {
            let path = source.join(name);
            if async_fs_io::try_exists(&path).await? {
                ensure!(
                    async_fs_io::symlink_metadata(&path).await?.is_file(),
                    "configuration must be a regular file: {}",
                    path.display()
                );
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
        paths.sort();
        Ok(paths)
    }

    /// The definitions in every other RDF file of `source`.
    pub(super) async fn elsewhere(
        &self,
        source: &Path,
        exclusions: SourceExclusions,
        output: PathBuf,
    ) -> Result<DefinitionFiles> {
        let files: Vec<PathBuf> = SourceWalk::new(source, discover::rdf)
            .skipping(output)
            .with_exclusions(exclusions)
            .with_definitions(super::super::definitions::PublicationDefinitions)
            .select()
            .await?
            .files
            .into_iter()
            .filter(|path| {
                !self.files.iter().any(|own| own.file.path() == path)
            })
            .collect(); // bounded: the source budget.
        DefinitionFiles::detect(source, &files)
            .await
            .context("read the definitions in the sources")
    }
}

impl HintFile {
    /// `definitions`, which a file of the project's own names or not.
    pub(super) fn found(definitions: &DefinitionFile, named: bool) -> Self {
        Self {
            file:  definitions.file.clone(),
            place: if named {
                HintPlace::Named
            } else {
                HintPlace::Elsewhere
            },
            site:  None,
            part:  definitions.part().filter(|_| !named),
        }
    }

    /// The collector of this file for `project`. Terms that this release does
    /// not know are left out of a file that is not the project's own, and so
    /// are the resources `omitted` of any file.
    pub(super) fn collector(
        &self,
        project: &str,
        processor: &str,
        omitted: Option<Arc<BTreeSet<NamedNode>>>,
    ) -> Result<Arc<dyn Collector>> {
        if let Some(site) = &self.site {
            return Ok(Arc::new(SitePage::new(
                project,
                processor,
                self.file.clone(),
                site.clone(),
            )));
        }
        let file = RdfFile::new(project, processor, self.file.clone())?
            .with_part(self.part.clone().map(SourcePart::Configuration))
            .omitting(omitted.unwrap_or_default());
        Ok(Arc::new(
            if self.place == HintPlace::Elsewhere {
                file.as_content()
            } else {
                file
            },
        ))
    }

    /// The place of each of `files`, by name.
    pub(super) fn places(files: &[Self]) -> Places {
        files
            .iter()
            .map(|file| (file.file.name().to_owned(), file.place))
            .collect() // bounded: `files`.
    }
}
