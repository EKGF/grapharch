//! The collectors that read a file found by discovery: one rule for every
//! website, whether or not the project has definitions.
use {
    super::graph_source::GraphSource,
    anyhow::Result,
    grapharch_collector_support::source::MAX_AUTHORED_BYTES,
    grapharch_collectors_asset::{
        TextAssetFile,
        published_artifact::PublishedArtifactFile,
    },
    grapharch_collectors_data::{
        TabularFile,
        api::{self, ApiFile},
        data_file::{DataFile, DataFormat},
        data_schema::{SchemaFile, SchemaLanguage},
        python::{self, PythonFile},
    },
    grapharch_collectors_image::LocalImageFile,
    grapharch_collectors_markdown::{MarkdownFile, SparqlFile},
    grapharch_collectors_use_cases::companion,
    grapharch_core::{
        Collector,
        UnreadableSource,
        collector_kind::CollectorKind,
        dataset::identity,
        page::{PageFormat, source_path},
        repository::resources::Document,
        source_file::SourceRoot,
        source_walk::LooseCode,
    },
    grapharch_rdf_io::rdf::{OwlSyntax, RdfSyntax},
    oxrdf::NamedNode,
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// Which Python files of a website are code, with a home in the Code chapter.
#[derive(Clone, Debug)]
pub enum PythonCode {
    /// None: the website has no code from its source directory.
    Omitted,
    /// Every file that the rule shows, but those with database models, which
    /// are a schema.
    Loose(LooseCode),
    /// Every file: the source directory is a Python project.
    Project,
}

impl PythonCode {
    /// The code of the directory `source`, where `rule` holds for files
    /// outside a Python project.
    pub async fn of(source: &Path, rule: LooseCode) -> Result<Self> {
        match async_fs_io::symlink_metadata(source.join("pyproject.toml")).await
        {
            Ok(metadata) if metadata.is_file() => Ok(Self::Project),
            Ok(_) => Ok(Self::Loose(rule)),
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) =>
            {
                Ok(Self::Loose(rule))
            },
            Err(error) => Err(error.into()),
        }
    }

    /// Whether the file at `relative` is code.
    pub fn holds(&self, relative: &Path) -> bool {
        python::supported(relative) &&
            match self {
                Self::Omitted => false,
                Self::Loose(rule) => rule.shows(relative),
                Self::Project => true,
            }
    }

    /// Whether the file at `relative` would be code if it were no script or
    /// test.
    pub fn leaves_out(&self, relative: &Path) -> bool {
        python::supported(relative) &&
            matches!(self, Self::Loose(rule) if !rule.shows(relative))
    }

    /// Whether the file at `relative` can be a schema.
    pub fn allows_schema(&self, relative: &Path) -> bool {
        !matches!(self, Self::Project) || !python::supported(relative)
    }

    /// Whether files with database models are left to their schema.
    pub fn leaves_models(&self) -> bool { matches!(self, Self::Loose(_)) }
}

/// One way to read a discovered file. A file can have several: a Turtle file
/// is a data file as well as a graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    /// A Markdown page, or a repository document such as `LICENSE`.
    Page,
    /// An RDF document or an OWL 2 ontology.
    Graph,
    /// A dataset distribution.
    Data,
    /// The columns of a CSV or TSV file.
    Table,
    /// The types and fields a schema declares.
    Schema,
    /// The operations of an HTTP API.
    Api,
    /// The declarations of Python code.
    Python,
    /// The text of a SPARQL query.
    Query,
    Image,
    Pdf,
    /// A text file that the website publishes as it is.
    Download,
}

impl Reader {
    /// How the file at `relative`, a path below the content root, is read:
    /// empty when nothing reads it. `python` decides which Python files are
    /// code.
    pub fn of(relative: &Path, python: &PythonCode) -> Vec<Self> {
        if Document::at(relative).is_some() ||
            PageFormat::of(relative).is_some()
        {
            return vec![Self::Page];
        }
        let schema = python.allows_schema(relative);
        let python = python.holds(relative);
        let format = DataFormat::of(relative);
        let graph =
            RdfSyntax::discovered(relative) || OwlSyntax::discovered(relative);
        // bounded: one entry per variant.
        let mut readers = Vec::new();
        for (reads, reader) in [
            (api::supported(relative), Self::Api),
            (format.is_some(), Self::Data),
            (
                matches!(format, Some(DataFormat::Csv | DataFormat::Tsv)),
                Self::Table,
            ),
            // Collected Python code is code: its home is Code, never Schemas.
            (
                schema && SchemaLanguage::of(relative).is_some(),
                Self::Schema,
            ),
            (python, Self::Python),
            (graph, Self::Graph),
            (companion(relative), Self::Query),
            (LocalImageFile::supported(relative), Self::Image),
            (PublishedArtifactFile::is_pdf(relative), Self::Pdf),
            (Self::is_download(relative), Self::Download),
        ] {
            if reads {
                readers.push(reader);
            }
        }
        readers
    }

    /// Whether a build collects the file at `relative` as something besides a
    /// download: every website finds these files.
    pub fn collects(relative: &Path, python: &PythonCode) -> bool {
        Self::of(relative, python)
            .iter()
            .any(|reader| *reader != Self::Download)
    }

    /// Whether what the file holds has a home in the Data or the Code
    /// chapter, not only as a page, an image or a download.
    pub fn is_data(self) -> bool {
        matches!(
            self,
            Self::Graph | Self::Data | Self::Schema | Self::Python
        )
    }

    /// Whether the website publishes the file at its own address. A `CNAME`
    /// decides the domain of the website, so only the one at its root counts.
    fn is_download(relative: &Path) -> bool {
        relative == Path::new("CNAME") ||
            relative
                .extension()
                .is_some_and(|ext| ext == "txt" || ext == "ttl")
    }

    /// Whether a configured collector of `kind` already reads a file this
    /// way, so that discovery must not read it a second time.
    fn is(self, kind: CollectorKind) -> bool {
        matches!(
            (self, kind),
            (
                Self::Page,
                CollectorKind::MarkdownFile | CollectorKind::MarkdownPage
            ) | (
                Self::Graph,
                CollectorKind::RdfFile | CollectorKind::OwlFile
            ) | (Self::Data, CollectorKind::DataFile) |
                (Self::Table, CollectorKind::TabularFile) |
                (Self::Schema, CollectorKind::DataSchemaFile) |
                (Self::Api, CollectorKind::ApiFile) |
                (Self::Query, CollectorKind::SparqlFile) |
                (Self::Image, CollectorKind::Image)
        )
    }
}

/// The files of one website's content directory.
pub struct DiscoveredFiles<'a> {
    pub project:    &'a NamedNode,
    /// The content root, which holds every file.
    pub root:       &'a Path,
    pub names:      &'a SourceRoot,
    /// Which Python files are code.
    pub python:     PythonCode,
    /// The collectors that the project configures for a file, by its path
    /// below the content root.
    // bounded: the configured collector budget.
    pub configured: &'a BTreeMap<String, Vec<CollectorKind>>,
}

impl DiscoveredFiles<'_> {
    /// How the file at `relative` is read, besides by the collectors that the
    /// project configures for it.
    pub fn readers(&self, relative: &str) -> Vec<Reader> {
        let mut readers = Reader::of(Path::new(relative), &self.python);
        if let Some(kinds) = self.configured.get(relative) {
            readers.retain(|reader| !kinds.iter().any(|kind| reader.is(*kind)));
        }
        readers
    }

    /// The collectors of the file at `path`. `page` adds what a website knows
    /// about its pages to the collector of one. A file that its collector
    /// refuses is reported as an error and left out. A Turtle file too large
    /// to publish as text has no download.
    pub async fn collectors(
        &self,
        path: &Path,
        page: impl Fn(MarkdownFile) -> Result<MarkdownFile>,
    ) -> Result<Vec<Arc<dyn Collector>>> {
        let relative = source_path(self.root, path)?;
        // bounded: one collector per reader.
        let mut work: Vec<Arc<dyn Collector>> = Vec::new();
        for reader in self.readers(&relative) {
            if reader == Reader::Download &&
                !work.is_empty() &&
                async_fs_io::metadata(path).await?.len() > MAX_AUTHORED_BYTES
            {
                // The graph and the data chapter still have the file.
                continue;
            }
            let processor = self.processor(reader, &relative);
            work.push(
                match self.collector(reader, path, &relative, &page).await {
                    Ok(collector) => collector,
                    Err(error) => {
                        Arc::new(UnreadableSource::new(
                            self.project.as_str(),
                            processor.as_str(),
                            self.names.file(path).name(),
                            &error,
                        ))
                    },
                },
            );
        }
        Ok(work)
    }

    /// The owner of what one reader contributes. Two readers of one file have
    /// their own, or the second contribution would replace the first.
    fn processor(&self, reader: Reader, relative: &str) -> NamedNode {
        identity("discovered-source", &[
            self.project.as_str(),
            &format!("{reader:?}"),
            relative,
        ])
    }

    async fn collector(
        &self,
        reader: Reader,
        path: &Path,
        relative: &str,
        page: &impl Fn(MarkdownFile) -> Result<MarkdownFile>,
    ) -> Result<Arc<dyn Collector>> {
        let project = self.project.as_str();
        let owner = self.processor(reader, relative);
        let owner = owner.as_str();
        let file = self.names.file(path);
        let root: PathBuf = self.root.to_owned();
        let refused = || anyhow::anyhow!("{relative} is not supported");
        Ok(match reader {
            Reader::Page => {
                Arc::new(page(MarkdownFile::in_site(
                    project, owner, root, file,
                )?)?)
            },
            Reader::Graph => {
                Arc::new(
                    GraphSource::new(project, owner, file)
                        .await?
                        .retaining_text()
                        .content(),
                )
            },
            Reader::Data => {
                Arc::new(
                    DataFile::new(self.project, self.root, file)?
                        .ok_or_else(refused)?,
                )
            },
            Reader::Table => {
                Arc::new(TabularFile::new(project, owner, file, None)?)
            },
            Reader::Schema => {
                Arc::new(
                    SchemaFile::new(self.project, self.root, file)?
                        .ok_or_else(refused)?,
                )
            },
            Reader::Api => {
                Arc::new(ApiFile::new(self.project, self.root, file)?)
            },
            Reader::Python => {
                Arc::new(
                    PythonFile::new(
                        self.project,
                        &NamedNode::new(owner)?,
                        file,
                        relative.to_owned(),
                    )?
                    .leaving_models(self.python.leaves_models()),
                )
            },
            Reader::Query => Arc::new(SparqlFile::new(project, owner, file)?),
            Reader::Image => {
                Arc::new(LocalImageFile::new(project, self.root, path).await?)
            },
            Reader::Pdf => {
                Arc::new(PublishedArtifactFile::pdf(
                    project,
                    path.to_owned(),
                    relative.to_owned(),
                )?)
            },
            Reader::Download => {
                Arc::new(TextAssetFile::new(project, owner, root, file)?)
            },
        })
    }
}

#[cfg(test)]
mod tests;
