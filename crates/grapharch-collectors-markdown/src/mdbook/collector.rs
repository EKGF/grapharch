//! The mdBook collector: `book.toml` gives the project, `SUMMARY.md` the
//! navigation. No preprocessor, renderer or script is ever run.
use {
    super::{
        config::{BookConfig, MAX_CONFIG_BYTES},
        summary::{MAX_SUMMARY_BYTES, Summary},
        warning::MdBookWarning,
    },
    crate::import_refinement::{
        ImportRefinement,
        ImportStream,
        ImportedWebsite,
    },
    anyhow::{Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        diagnostics::{Diagnostic, Severity},
        namespace::term,
        quality_result::QualityResult,
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
    tokio::io::AsyncReadExt,
};

const SUMMARY_FILE: &str = "SUMMARY.md";

/// One mdBook, identified by its `book.toml`.
pub struct MdBook {
    pub project: NamedNode,
    pub target:  NamedNode,
    pub profile: NamedNode,
    root:        PathBuf,
    path:        PathBuf,
    source:      NamedNode,
    refinement:  ImportRefinement,
}

/// The pages of a book.
pub struct BookContent {
    /// Their directory, relative to `book.toml`.
    pub directory: String,
    /// The home page, relative to that directory, unless it is `README.md`.
    pub home:      Option<String>,
}

impl MdBook {
    /// Import the book at `path`, whose identity is `source` wherever it is
    /// read.
    pub async fn new(
        root: &Path,
        path: &Path,
        source: impl Into<NamedNode>,
    ) -> Result<Self> {
        let source = source.into();
        ensure!(
            async_fs_io::symlink_metadata(path).await?.is_file(),
            "book.toml must be a regular file"
        );
        let project = identity("mdbook-project", &[source.as_str()]);
        Ok(Self {
            target: identity("mdbook-target", &[project.as_str()]),
            profile: identity("mdbook-profile", &[project.as_str()]),
            project,
            root: root.to_owned(),
            path: path.to_owned(),
            source,
            refinement: ImportRefinement::default(),
        })
    }

    /// Leave out what hints about the website replace.
    pub fn refined_by(mut self, refinement: ImportRefinement) -> Self {
        self.refinement = refinement;
        self
    }

    /// The pages of the book at `path`, without those that `refinement`
    /// leaves out.
    pub async fn content(
        root: &Path,
        path: &Path,
        refinement: &ImportRefinement,
    ) -> Result<BookContent> {
        let body = Self::read(path, MAX_CONFIG_BYTES).await?;
        let config = BookConfig::parse(&body)?;
        let docs = grapharch_core::source_discovery::discovery::directory(
            root,
            &config.source,
        )
        .await?;
        let outline =
            Self::read(&docs.join(SUMMARY_FILE), MAX_SUMMARY_BYTES).await?;
        let home = Summary::parse(&outline)?
            .without_excluded(&docs, refinement)
            .home(&docs, refinement)
            .await?;
        Ok(BookContent { directory: config.source, home })
    }

    async fn read(path: &Path, limit: u64) -> Result<String> {
        ensure!(
            async_fs_io::metadata(path).await?.len() <= limit,
            "{} exceeds {limit} bytes",
            path.display()
        );
        let mut body = String::new(); // bounded: at most limit plus one byte.
        async_fs_io::AsyncFile::open(path)
            .await?
            .take(limit + 1)
            .read_to_string(&mut body)
            .await?;
        ensure!(
            body.len() as u64 <= limit,
            "{} grew while read",
            path.display()
        );
        Ok(body)
    }

    async fn diagnose(
        &self,
        stream: &mut ImportStream<'_>,
        source: &NamedNode,
        warning: &MdBookWarning,
    ) -> Result<()> {
        let message = warning.to_string();
        let diagnostic = identity("mdbook-import-diagnostic", &[
            self.source.as_str(),
            &message,
        ]);
        let issue = Diagnostic::new(
            Severity::Warning,
            warning.code(),
            message,
            source.as_str(),
        );
        for quad in QualityResult::contributed(source, diagnostic, &issue)? {
            stream.write(quad).await?;
        }
        Ok(())
    }
}

#[async_trait]
impl Collector for MdBook {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: "urn:grapharch:mdbook-configuration",
            source:    self.source.as_str(),
            describes: Described::File(self.path.clone().into()),
        })
    }

    fn role(&self) -> grapharch_core::SourceRole {
        grapharch_core::SourceRole::Definition
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let mut stream = ImportStream {
            stream,
            website: ImportedWebsite {
                project: &self.project,
                target:  &self.target,
                profile: &self.profile,
            },
            refinement: &self.refinement,
        };
        let stream = &mut stream;
        let body = Self::read(&self.path, MAX_CONFIG_BYTES).await?;
        let config = BookConfig::parse(&body)?;
        let docs = grapharch_core::source_discovery::discovery::directory(
            &self.root,
            &config.source,
        )
        .await?;
        ensure!(
            docs != self.root,
            "book.toml src must be a child directory of the book"
        );
        let outline =
            Self::read(&docs.join(SUMMARY_FILE), MAX_SUMMARY_BYTES).await?;
        let summary =
            Summary::parse(&outline)?.without_excluded(&docs, &self.refinement);
        let profile = self.profile.clone();
        let scope = identity("mdbook-scope", &[self.project.as_str()]);
        let source = self.source.clone();
        let renderer = grapharch_core::definitions::Renderer::Website.iri();
        for quad in [
            q(&self.project, "type", term("Project")),
            title(&self.project, &config.title),
            q(
                &self.project,
                "contentSource",
                lit(&config.source),
            ),
            q(
                &self.project,
                "excludeSourcePath",
                lit(SUMMARY_FILE),
            ),
            q(&self.project, "target", self.target.clone()),
            q(&self.target, "type", term("Target")),
            q(&self.target, "scope", scope.clone()),
            q(&self.target, "profile", profile.clone()),
            q(&self.target, "renderer", renderer),
            q(&self.target, "destination", lit("site")),
            q(&scope, "type", term("Scope")),
            q(&profile, "type", term("Profile")),
            q(&profile, "layout", lit("documentation")),
            q(&source, "sourceMarkup", lit(&body)),
            q(
                &source,
                "contentDigest",
                lit(&hex::encode(Sha256::digest(body.as_bytes()))),
            ),
            dc(
                &self.project,
                "http://www.w3.org/ns/prov#wasDerivedFrom",
                source.clone(),
            ),
        ] {
            stream.write(quad).await?;
        }
        if let Some(description) = &config.description {
            stream
                .write(dc(
                    &self.project,
                    "http://purl.org/dc/terms/description",
                    lit(description),
                ))
                .await?;
        }
        if let Some(repository) = &config.repository {
            stream
                .write(q(
                    &self.project,
                    "repository",
                    NamedNode::new(repository.as_str())?,
                ))
                .await?;
        }
        if let Some(home) = summary.home(&docs, &self.refinement).await? {
            stream
                .write(q(&self.project, "homeSourcePath", lit(&home)))
                .await?;
        }
        for warning in &config.warnings {
            self.diagnose(stream, &source, warning).await?;
        }
        if !self.refinement.replaces(&term("navigation")) {
            summary.write(stream, &profile, &docs).await?;
        }
        let mut digest = Sha256::new();
        digest.update(body.as_bytes());
        digest.update([0]);
        digest.update(outline.as_bytes());
        Ok(self.refinement.revision(format!(
            "mdbook-v1:{}",
            hex::encode(digest.finalize())
        )))
    }
}

fn lit(value: &str) -> Literal { Literal::new_simple_literal(value) }

fn dc(subject: &NamedNode, predicate: &str, value: impl Into<Term>) -> Quad {
    Quad::new(
        subject.clone(),
        NamedNode::new_unchecked(predicate),
        value,
        GraphName::DefaultGraph,
    )
}

pub(super) fn q(
    subject: &NamedNode,
    predicate: &str,
    value: impl Into<Term>,
) -> Quad {
    let predicate = if predicate == "type" {
        NamedNode::new_unchecked(grapharch_core::namespace::RDF_TYPE)
    } else {
        term(predicate)
    };
    Quad::new(
        subject.clone(),
        predicate,
        value,
        GraphName::DefaultGraph,
    )
}

pub(super) fn title(subject: &NamedNode, value: &str) -> Quad {
    dc(
        subject,
        "http://purl.org/dc/terms/title",
        lit(value),
    )
}
