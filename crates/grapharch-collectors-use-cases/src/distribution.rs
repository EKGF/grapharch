//! One RDF file of the use case dataset. Its statements are collected by
//! the collector of its syntax; this records the file and what it names.
use {
    crate::{
        facts::{ClaimedFile, Format, PROCESSOR, count, fact},
        scan::FileScan,
    },
    anyhow::Result,
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        namespace::term,
        source_file::SourceFile,
        writer::ContributionStream,
    },
    grapharch_rdf_io::rdf::RdfSyntax,
    oxrdf::NamedNode,
    std::path::Path,
};

pub(crate) struct UseCaseFile {
    file:       ClaimedFile,
    syntax:     RdfSyntax,
    statements: Option<u64>,
    // bounded: the use cases, stories and datasets of one file.
    owners:     Vec<NamedNode>,
    // bounded: the query references of one file.
    missing:    Vec<String>,
    unnamed:    Vec<String>,
}

impl UseCaseFile {
    pub(crate) fn new(
        project: &NamedNode,
        root: &Path,
        file: SourceFile,
        scan: &FileScan,
        missing: Vec<String>,
        unnamed: Vec<String>,
    ) -> Result<Self> {
        Ok(Self {
            file: ClaimedFile::new(project, root, file)?,
            syntax: scan.syntax,
            statements: scan.statements,
            owners: scan
                .owners
                .iter()
                .map(|owner| &owner.iri)
                .chain(&scan.datasets)
                .cloned()
                .collect(),
            missing,
            unnamed,
        })
    }
}

#[async_trait]
impl Collector for UseCaseFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.file.project.as_str(),
            processor: PROCESSOR,
            source:    self.file.file.name(),
            describes: Described::File(self.file.file.clone()),
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let bytes = async_fs_io::metadata(self.file.file.path()).await?.len();
        self.file
            .describe(stream, Format {
                media_type: self.syntax.media_type().to_owned(),
                label: self.syntax.to_string(),
                bytes,
            })
            .await?;
        if let Some(statements) = self.statements {
            fact(
                stream,
                &self.file.distribution(),
                term("statementCount"),
                count(statements),
            )
            .await?;
        }
        for owner in &self.owners {
            fact(
                stream,
                owner,
                term("definedIn"),
                self.file.distribution().into(),
            )
            .await?;
        }
        for name in &self.missing {
            self.file
                .issue(
                    stream,
                    "use-case-query-missing",
                    format!(
                        "{} names the query file {name:?}, which is not in \
                         its directory or a directory above it",
                        self.file.relative
                    ),
                    "Add the query file or correct its name",
                )
                .await?;
        }
        for name in &self.unnamed {
            self.file
                .issue(
                    stream,
                    "use-case-query-unnamed-implementation",
                    format!(
                        "{} names the query file {name:?} on a blank node, so \
                         its text has no implementation to belong to",
                        self.file.relative
                    ),
                    "Give the story implementation an IRI",
                )
                .await?;
        }
        Ok(format!(
            "use-case-file-v1:{}:{bytes}:{}:{:?}:{:?}:{:?}",
            self.file.relative,
            self.statements.unwrap_or_default(),
            self.owners,
            self.missing,
            self.unnamed
        ))
    }
}
