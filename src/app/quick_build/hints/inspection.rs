//! The hints of some files, before anything else is collected.
use {
    super::{
        super::overlay::SiteOverlay,
        files::HintFile,
        merge::Merged,
        statement::Places,
        theme::UnbasedTheme,
    },
    anyhow::{Context, Result},
    grapharch_collectors_git::checkouts::Checkouts,
    grapharch_core::{
        dataset::{Dataset, Stage},
        namespace::term,
        theme::Builtin,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, NamedNode, Quad, vocab::rdf},
    std::{path::Path, sync::Arc},
};

/// Owns the statements that refine the inferred publication.
pub(in crate::app::quick_build) const PROCESSOR: &str =
    "urn:grapharch:site-hints";

/// The hints of some files, in a dataset of their own.
pub(super) struct Inspection {
    dataset:           Dataset,
    pub(super) view:   RevisionView,
    pub(super) places: Places,
}

impl Inspection {
    pub(super) async fn of(files: &[HintFile]) -> Result<Self> {
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let writer = match files.first() {
            Some(first) => {
                let project = NamedNode::new_unchecked(PROCESSOR);
                writer.identifying(Arc::new(
                    Checkouts::around(&project, first.file.path()).await?,
                ))
            },
            None => writer,
        };
        let collected = async {
            // What a file is reported for names the project.
            let mut project = writer
                .begin(
                    PROCESSOR,
                    PROCESSOR,
                    "urn:grapharch:site-hints:project",
                    "site-hints-v1",
                )
                .await?;
            project
                .write(Quad::new(
                    NamedNode::new_unchecked(PROCESSOR),
                    rdf::TYPE,
                    term("Project"),
                    GraphName::DefaultGraph,
                ))
                .await?;
            project.complete().await?;
            for file in files {
                file.collector(PROCESSOR, PROCESSOR, None)?
                    .collect(&writer)
                    .await
                    .with_context(|| format!("read {}", file.file.name()))?;
            }
            anyhow::Ok(())
        }
        .await;
        drop(writer);
        worker.await??;
        collected?;
        let view =
            RevisionView::new(dataset.clone(), dataset.snapshot().await?);
        Ok(Self { dataset, view, places: HintFile::places(files) })
    }

    /// What the merged statements decide, read as the statements of one
    /// overlay.
    pub(super) async fn settings(
        self,
        merged: &Merged,
        root: &Path,
    ) -> Result<SiteOverlay> {
        let node = NamedNode::new_unchecked(PROCESSOR);
        let base = UnbasedTheme::of(&self.view, merged)
            .await?
            .map(|theme| theme.refining(Builtin::Repository.iri()));
        let (writer, worker) =
            GraphWriter::spawn(self.dataset.clone(), 8, 4 * 1024 * 1024)?;
        let written = async {
            let mut stream = writer
                .begin_stage(
                    PROCESSOR,
                    "urn:grapharch:site-hints:merged",
                    PROCESSOR,
                    "site-hints-v1",
                    Stage::Document,
                )
                .await?;
            for quad in merged.about(&node).into_iter().chain(base) {
                stream.write(quad).await?;
            }
            stream.complete().await
        }
        .await;
        drop(writer);
        worker.await??;
        written?;
        let view = RevisionView::new(
            self.dataset.clone(),
            self.dataset.snapshot().await?,
        );
        let settings = SiteOverlay::read(&view, &node, root)
            .await
            .with_context(|| {
                format!(
                    "read what {} states about the website",
                    merged.files().collect::<Vec<_>>().join(", ")
                )
            })?;
        // Here a statement still belongs to the file that makes it.
        self.view.require_declared_terms().await?;
        Ok(settings)
    }
}
