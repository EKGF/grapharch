//! Publication definitions are recognized by content: an RDF file that types
//! a resource with a GraphArch publication class, wherever it lives.
use {
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        namespace::{RDF_TYPE, term},
        source_file::{SourceFile, SourceRoot},
        source_walk::SiteDefinitions,
    },
    grapharch_rdf_io::{
        MAX_RDF_BYTES,
        rdf::{Head, QuadReader, ReadBounds, SourceSyntax},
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

/// One RDF file that configures a publication.
#[derive(Clone, Debug)]
pub(in crate::app::quick_build) struct DefinitionFile {
    pub(in crate::app::quick_build) file:     SourceFile,
    /// The path relative to the source root, with `/` separators.
    pub(in crate::app::quick_build) relative: String,
    /// The `ga:Project` resources the file declares.
    // bounded: the projects of one budgeted RDF file.
    pub(in crate::app::quick_build) projects: BTreeSet<NamedNode>,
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
        let mut found = Vec::new();
        for path in files
            .iter()
            .filter(|path| super::super::discover::rdf(path))
        {
            let file = names.file(path);
            if let Some(projects) = declared(&file).await? {
                let relative = grapharch_core::page::source_path(root, path)?;
                found.push(DefinitionFile { file, relative, projects });
            }
        }
        Ok(Self(found))
    }

    pub(in crate::app::quick_build) fn iter(
        &self,
    ) -> impl Iterator<Item = &DefinitionFile> {
        self.0.iter()
    }

    /// Whether `path` is a definitions file, which is configuration, never
    /// a data artefact or page.
    pub(in crate::app::quick_build) fn contains(&self, path: &Path) -> bool {
        self.0.iter().any(|file| file.file.path() == path)
    }
}

/// The definitions files of a source tree, for its discovery.
pub(in crate::app::quick_build) struct PublicationDefinitions;

#[async_trait]
impl SiteDefinitions for PublicationDefinitions {
    async fn contains(&self, path: &Path) -> Result<bool> {
        Ok(super::super::discover::rdf(path) &&
            declared(&path.to_owned().into()).await?.is_some())
    }
}

/// The projects the RDF file `file` declares, or `None` when it configures
/// nothing.
async fn declared(file: &SourceFile) -> Result<Option<BTreeSet<NamedNode>>> {
    let path = file.path();
    // Too large to configure anything; as content it is reported with an
    // rdf-file-too-large issue.
    if async_fs_io::metadata(path).await?.len() > MAX_RDF_BYTES {
        return Ok(None);
    }
    let bytes = async_fs_io::read_bounded(path, MAX_RDF_BYTES as usize)
        .await
        .with_context(|| format!("read {}", path.display()))?;
    ensure!(
        bytes.len() as u64 <= MAX_RDF_BYTES,
        "RDF file exceeds the byte budget: {}",
        path.display()
    );
    scan(file, &bytes).await
}

/// The projects a definitions file declares, or `None` for a file that
/// configures nothing.
async fn scan(
    file: &SourceFile,
    bytes: &[u8],
) -> Result<Option<BTreeSet<NamedNode>>> {
    let path = file.path();
    let format = match SourceSyntax::detect(path, &Head::from_bytes(bytes)) {
        Some(SourceSyntax::Rdf(format)) => format,
        // Publication definitions are RDF; an OWL document configures
        // nothing.
        Some(SourceSyntax::Owl(_)) => return Ok(None),
        None => anyhow::bail!("unsupported RDF format: {}", path.display()),
    };
    let base = file.base()?;
    let classes: Vec<Term> = DEFINITION_CLASSES
        .iter()
        .map(|class| term(class).into())
        .collect(); // bounded: DEFINITION_CLASSES.
    let project: Term = term("Project").into();
    let mut definitions = false;
    let mut projects = BTreeSet::new();
    let mut reader = QuadReader::new(
        bytes,
        format,
        base.as_str(),
        ReadBounds::for_document(
            std::num::NonZeroUsize::new(MAX_RDF_BYTES as usize)
                .context("the RDF byte limit is positive")?,
        ),
    )?;
    loop {
        // A file that cannot be parsed configures nothing; as content it is
        // skipped with an invalid-rdf-file-skipped issue.
        let quad = match reader.next_quad().await {
            Ok(Some(quad)) => quad,
            Ok(None) => break,
            Err(error) if error.is_document_error() => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if quad.predicate.as_str() != RDF_TYPE ||
            !classes.contains(&quad.object)
        {
            continue;
        }
        definitions = true;
        if quad.object == project {
            let Term::NamedNode(subject) = Term::from(quad.subject) else {
                anyhow::bail!(
                    "{} declares a ga:Project without an IRI",
                    path.display()
                )
            };
            projects.insert(subject);
        }
    }
    Ok(definitions.then_some(projects))
}
