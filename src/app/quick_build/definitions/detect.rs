//! Publication definitions are recognized by content: an RDF file that types
//! a resource with a GraphArch publication class, wherever it lives.
use {
    super::nested::NestedRepositories,
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_collector_support::source_part::{
        Configuration,
        PartReader,
        SourcePart,
    },
    grapharch_core::{
        namespace::{RDF_TYPE, term},
        source_file::{SourceFile, SourceRoot},
        source_walk::SiteDefinitions,
    },
    grapharch_rdf_io::{
        MAX_RDF_BYTES,
        rdf::{FailedLine, Head, QuadReader, ReadBounds, SourceSyntax},
    },
    oxrdf::{NamedNode, Term},
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    },
};

/// Classes whose instances configure a publication rather than describe
/// data: a file typing any resource with one of them is a definitions file.
const DEFINITION_CLASSES: [&str; 9] = [
    "Project",
    "Target",
    "Scope",
    "Profile",
    "SiteOverlay",
    "Navigation",
    "SiteFooter",
    "CollectorUse",
    "DocumentorUse",
];

const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";

/// One RDF file that configures a publication.
#[derive(Clone, Debug)]
pub(in crate::app::quick_build) struct DefinitionFile {
    pub(in crate::app::quick_build) file:     SourceFile,
    /// The path relative to the source root, with `/` separators.
    pub(in crate::app::quick_build) relative: String,
    /// The `ga:Project` resources the file declares.
    // bounded: the projects of one budgeted RDF file.
    pub(in crate::app::quick_build) projects: BTreeSet<NamedNode>,
    /// The file declares a project or a site overlay.
    pub(in crate::app::quick_build) refines:  bool,
    /// The file documents an ontology that has hints of its own, so it is
    /// also content.
    content:                                  bool,
    /// Its configuration, when it describes something else too.
    mixed:                                    Option<Configuration>,
    /// The file belongs to another repository inside the source directory,
    /// so it says nothing about this website unless the project names it.
    pub(in crate::app::quick_build) nested:   bool,
}

impl DefinitionFile {
    /// The configuration in a file that the website also publishes without
    /// it, because it describes something else too. An ontology with hints
    /// is published as a whole.
    pub(in crate::app::quick_build) fn part(&self) -> Option<Configuration> {
        self.mixed.clone().filter(|_| !self.content)
    }
}

/// Every definitions file among the discovered sources, in path order.
#[derive(Debug, Default)]
pub(in crate::app::quick_build) struct DefinitionFiles(
    // bounded: the discovery source budget.
    Vec<DefinitionFile>,
);

impl DefinitionFiles {
    /// Read every discovered RDF file and keep those that configure a
    /// publication.
    pub(in crate::app::quick_build) async fn detect(
        root: &Path,
        files: &[PathBuf],
    ) -> Result<Self> {
        let names = SourceRoot::enclosing(root).await?;
        let mut repositories = NestedRepositories::of(root);
        let mut found = Vec::new();
        for path in files
            .iter()
            .filter(|path| super::super::discover::rdf(path))
        {
            let file = names.file(path);
            // As content, a file that cannot be parsed is skipped with an
            // invalid-rdf-file-skipped issue.
            if let FileContent::Definitions(declared) =
                FileContent::of(&file).await?
            {
                found.push(DefinitionFile {
                    file,
                    relative: grapharch_core::page::source_path(root, path)?,
                    projects: declared.projects,
                    refines: declared.refines,
                    content: declared.ontology && !declared.configures,
                    mixed: declared.mixed,
                    nested: repositories.hold(path).await?,
                });
            }
        }
        Ok(Self(found))
    }

    pub(in crate::app::quick_build) fn iter(
        &self,
    ) -> impl Iterator<Item = &DefinitionFile> {
        self.0.iter()
    }

    /// Whether `path` is a definitions file that is configuration only,
    /// never a data artefact or page.
    pub(in crate::app::quick_build) fn contains(&self, path: &Path) -> bool {
        self.0.iter().any(|file| {
            file.file.path() == path && !file.content && file.mixed.is_none()
        })
    }

    /// The part of the file at `path` that the website publishes, when that
    /// is not all of it.
    pub(in crate::app::quick_build) fn content(
        &self,
        path: &Path,
    ) -> Option<SourcePart> {
        self.0
            .iter()
            .find(|file| file.file.path() == path)
            .and_then(DefinitionFile::part)
            .map(SourcePart::Content)
    }

    /// These definitions, of which the project's own name the files `named`.
    /// Such a file is configuration, whatever else it describes.
    pub(in crate::app::quick_build) fn naming(
        mut self,
        named: &[String],
    ) -> Self {
        for file in &mut self.0 {
            if named.contains(&file.relative) {
                file.mixed = None;
            }
        }
        self
    }

    /// These definitions, without those of files that a build leaves out.
    pub(in crate::app::quick_build) fn among(&self, files: &[PathBuf]) -> Self {
        Self(
            self.0
                .iter()
                .filter(|file| {
                    files.iter().any(|path| path == file.file.path())
                })
                .cloned()
                .collect(), // bounded: `self`.
        )
    }
}

/// The definitions files of a source tree, for its discovery.
pub(in crate::app::quick_build) struct PublicationDefinitions;

#[async_trait]
impl SiteDefinitions for PublicationDefinitions {
    async fn contains(&self, path: &Path) -> Result<bool> {
        Ok(super::super::discover::rdf(path) &&
            matches!(
                FileContent::of(&path.to_owned().into()).await?,
                FileContent::Definitions(_)
            ))
    }
}

/// What an RDF file holds, as far as a build is configured by it.
#[derive(Debug)]
pub(in crate::app::quick_build) enum FileContent {
    /// It has no statement.
    Nothing,
    /// It cannot be parsed, for this reason.
    Unreadable(String),
    /// It configures nothing.
    Statements,
    /// It configures a publication or a website.
    Definitions(Declared),
}

/// The definitions that one file declares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::app::quick_build) struct Declared {
    /// The `ga:Project` resources with an IRI.
    // bounded: the projects of one budgeted RDF file.
    projects: BTreeSet<NamedNode>,
    /// It declares a project or a site overlay.
    refines:    bool,
    /// It defines how a publication is made, and not only a website's hints.
    configures: bool,
    /// It declares an ontology, which a website documents.
    ontology:   bool,
    /// Its configuration, when it describes something else too.
    mixed:      Option<Configuration>,
}

fn bounds() -> Result<ReadBounds> {
    Ok(ReadBounds::for_document(
        std::num::NonZeroUsize::new(MAX_RDF_BYTES as usize)
            .context("the RDF byte limit is positive")?,
    ))
}

impl FileContent {
    pub(in crate::app::quick_build) async fn of(
        file: &SourceFile,
    ) -> Result<Self> {
        let path = file.path();
        // Too large to configure anything; as content it is reported with an
        // rdf-file-too-large issue.
        if async_fs_io::metadata(path).await?.len() > MAX_RDF_BYTES {
            return Ok(Self::Statements);
        }
        let bytes = async_fs_io::read_bounded(path, MAX_RDF_BYTES as usize)
            .await
            .with_context(|| format!("read {}", path.display()))?;
        ensure!(
            bytes.len() as u64 <= MAX_RDF_BYTES,
            "RDF file exceeds the byte budget: {}",
            path.display()
        );
        Self::scan(file, &bytes).await
    }

    async fn scan(file: &SourceFile, bytes: &[u8]) -> Result<Self> {
        let format =
            match SourceSyntax::detect(file.path(), &Head::from_bytes(bytes)) {
                Some(SourceSyntax::Rdf(format)) => format,
                // Definitions are RDF; an OWL document configures nothing.
                Some(SourceSyntax::Owl(_)) => return Ok(Self::Statements),
                None => {
                    return Ok(Self::Unreadable(
                        "its RDF format is not supported".to_owned(),
                    ));
                },
            };
        let base = file.base()?;
        let class = |name: &str| Term::from(term(name));
        let classes: Vec<Term> =
            DEFINITION_CLASSES.iter().map(|name| class(name)).collect(); // bounded: DEFINITION_CLASSES.
        let (project, overlay) = (class("Project"), class("SiteOverlay"));
        let ontology: Term = NamedNode::new_unchecked(OWL_ONTOLOGY).into();
        let mut declared = Declared::default();
        let mut empty = true;
        let mut reader =
            QuadReader::new(bytes, format, base.as_str(), bounds()?)?;
        loop {
            let quad = match reader.next_quad().await {
                Ok(Some(quad)) => quad,
                Ok(None) => break,
                Err(error) if error.is_document_error() => {
                    return Ok(Self::Unreadable(format!(
                        "{error}, at or before line {}",
                        FailedLine::of(bytes, format, base.as_str(), bounds()?)
                            .await?
                    )));
                },
                Err(error) => return Err(error.into()),
            };
            empty = false;
            if quad.predicate.as_str() != RDF_TYPE {
                continue;
            }
            declared.ontology |= quad.object == ontology;
            if !classes.contains(&quad.object) {
                continue;
            }
            if quad.object == project {
                declared.refines = true;
                if let Term::NamedNode(subject) = Term::from(quad.subject) {
                    declared.projects.insert(subject);
                }
            } else if quad.object == overlay {
                declared.refines = true;
            } else {
                declared.configures = true;
            }
        }
        Ok(if empty {
            Self::Nothing
        } else if declared.refines || declared.configures {
            let mut parts = PartReader::default();
            let mut reader =
                QuadReader::new(bytes, format, base.as_str(), bounds()?)?;
            while let Some(quad) = reader.next_quad().await? {
                parts.observe(&quad);
            }
            declared.mixed = parts.finish();
            Self::Definitions(declared)
        } else {
            Self::Statements
        })
    }
}
