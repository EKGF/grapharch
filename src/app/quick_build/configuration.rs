//! What a repository's GraphArch configuration file asks of `grapharch build`:
//! a complete publication (a `ga:Project` with its targets), or a
//! `ga:SiteOverlay` whose statements are layered on the zero-configuration
//! website.
use {
    super::overlay::SiteOverlay,
    anyhow::{Context, Result, bail},
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        namespace::term,
        source_file::{SourceFile, SourceRoot},
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_rdf_io::{
        MAX_RDF_BYTES,
        rdf::{QuadReader, RdfSyntax, ReadBounds},
    },
    oxrdf::{NamedNode, Term},
    std::{
        num::NonZeroUsize,
        path::{Path, PathBuf},
    },
};

/// A configuration file found at a conventional location of the source root.
pub(super) struct ConfigurationFile(PathBuf);

/// The kind of build a configuration file selects.
pub(super) enum Configuration {
    /// A `ga:Project` declares its own targets, scopes and profiles; the
    /// configured publication pipeline builds it.
    Publication,
    /// Statements that refine the zero-configuration website.
    Overlay(Box<SiteOverlay>),
}

impl ConfigurationFile {
    pub(super) fn new(path: PathBuf) -> Self { Self(path) }

    pub(super) fn path(&self) -> &Path { &self.0 }

    /// Whether the file is RDF that states nothing. One that cannot be read
    /// is for [`Self::inspect`] to report.
    pub(super) async fn has_no_statement(&self) -> Result<bool> {
        let file: SourceFile = self.0.clone().into();
        let bytes = async_fs_io::read_bounded(&self.0, MAX_RDF_BYTES as usize)
            .await
            .with_context(|| format!("read {}", self.0.display()))?;
        let mut reader = QuadReader::new(
            bytes.as_slice(),
            RdfSyntax::Turtle,
            file.base()?.as_str(),
            ReadBounds::for_document(
                NonZeroUsize::new(MAX_RDF_BYTES as usize)
                    .context("the RDF byte limit is positive")?,
            ),
        )?;
        Ok(matches!(reader.next_quad().await, Ok(None)))
    }

    /// Read the file in isolation and decide which build it selects.
    pub(super) async fn inspect(&self, root: &Path) -> Result<Configuration> {
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let result = RdfFile::new(
            "urn:grapharch:configuration-inspection",
            "urn:grapharch:configuration-inspection",
            SourceRoot::enclosing(root).await?.file(&self.0),
        )?
        .collect(&writer)
        .await;
        drop(writer);
        worker.await??;
        result?;
        let view =
            RevisionView::new(dataset.clone(), dataset.snapshot().await?);
        let declared = Declared::read(&dataset, &view).await?;
        let path = self.0.display();
        match declared {
            Declared { project: true, overlays, .. }
                if !overlays.is_empty() =>
            {
                bail!(
                    "{path} declares both a ga:Project and a ga:SiteOverlay; \
                     a ga:Project replaces the zero-configuration website, so \
                     move its theme, registry and exclusions to its profile \
                     and project, or remove the ga:Project to layer the \
                     overlay on the generated website"
                )
            },
            Declared { project: true, .. } => Ok(Configuration::Publication),
            Declared { overlays, publication_parts, .. } => {
                match overlays.as_slice() {
                    [] => {
                        bail!(
                            "{path} declares no ga:Project and no \
                             ga:SiteOverlay. To add a theme, a site registry, \
                             exclusions or footer groups to the \
                             zero-configuration website, declare them on one \
                             `a ga:SiteOverlay` resource; a complete \
                             publication declares a ga:Project with a \
                             ga:target"
                        )
                    },
                    [overlay] => {
                        if let Some(kind) = publication_parts {
                            bail!(
                                "{path} declares a ga:{kind} beside its \
                                 ga:SiteOverlay. An overlay keeps the \
                                 zero-configuration scope, target and \
                                 generated header, sidebar and footer; a \
                                 scope or target is needed only by a \
                                 ga:Project that replaces them"
                            )
                        }
                        Ok(Configuration::Overlay(Box::new(
                            SiteOverlay::read(&view, overlay, self, root)
                                .await?,
                        )))
                    },
                    _ => {
                        bail!(
                            "{path} declares more than one ga:SiteOverlay; \
                             merge them into one"
                        )
                    },
                }
            },
        }
    }
}

/// The configuration roots a file declares.
struct Declared {
    project:           bool,
    // bounded: at most two, enough to reject ambiguity.
    overlays:          Vec<NamedNode>,
    /// A `ga:Scope` or `ga:Target` without a project, by local name.
    publication_parts: Option<&'static str>,
}

impl Declared {
    async fn read(dataset: &Dataset, view: &RevisionView) -> Result<Self> {
        let project = Self::any(dataset, view, "Project").await?;
        let mut overlays = Vec::new();
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?o WHERE {{ {} }} ORDER BY ?o LIMIT 2",
                view.pattern(&format!("?o a {}", term("SiteOverlay")), 0)
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(overlay) = &row["o"] else {
                bail!("a ga:SiteOverlay requires an IRI")
            };
            overlays.push(overlay.clone());
        }
        let mut publication_parts = None;
        for kind in ["Scope", "Target"] {
            if publication_parts.is_none() &&
                Self::any(dataset, view, kind).await?
            {
                publication_parts = Some(kind);
            }
        }
        Ok(Self { project, overlays, publication_parts })
    }

    async fn any(
        dataset: &Dataset,
        view: &RevisionView,
        class: &str,
    ) -> Result<bool> {
        let mut rows = dataset
            .select(format!(
                "SELECT ?s WHERE {{ {} }} LIMIT 1",
                view.pattern(&format!("?s a {}", term(class)), 0)
            ))
            .await?;
        Ok(rows.next().await?.is_some())
    }
}
