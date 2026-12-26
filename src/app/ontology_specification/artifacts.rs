//! A rendered ontology specification, retained as published artifacts of the
//! website that hosts it.
use {
    anyhow::Result,
    grapharch_collectors_asset::published_artifact::PublishedArtifactFile,
    grapharch_core::{
        Collector,
        collect_all,
        stable_route::PdfRoute,
        writer::GraphWriter,
    },
    oxrdf::NamedNode,
    std::{path::PathBuf, sync::Arc},
};

/// Where a rendered specification's PDF edition goes.
pub(crate) enum PdfDestination<'a> {
    /// Beside the specification's other files.
    Beside,
    /// Where the website routes PDFs.
    Route(&'a PdfRoute),
    /// Nowhere: another PDF covers the specification.
    Omitted,
}

/// The files of one rendered specification, staged until they are retained.
pub(crate) struct RenderedSpecification {
    pub(super) directory: PathBuf,
    pub(super) files:     Vec<String>,
    /// The specification's own documentation graph.
    pub(super) archive:   PathBuf,
    /// What that graph holds.
    pub(super) snapshot:  NamedNode,
    pub(super) _stage:    tempfile::TempDir,
}

impl RenderedSpecification {
    /// Collect every rendered file, and the specification's graph, as
    /// artifacts of `project` beneath `destination`; the PDF edition goes
    /// where `pdf` says.
    pub(crate) async fn retain(
        self,
        project: &str,
        destination: &str,
        pdf: PdfDestination<'_>,
        writer: &GraphWriter,
    ) -> Result<()> {
        // bounded: the files of one rendered specification.
        let mut work: Vec<Arc<dyn Collector>> = Vec::new();
        for file in &self.files {
            if file.ends_with(".pdf") && matches!(pdf, PdfDestination::Omitted)
            {
                continue;
            }
            work.push(Arc::new(PublishedArtifactFile::new(
                project,
                self.directory.join(file),
                match pdf {
                    PdfDestination::Route(route) if file.ends_with(".pdf") => {
                        route.as_str().to_owned()
                    },
                    _ => format!("{destination}/{file}"),
                },
            )?));
        }
        work.push(Arc::new(PublishedArtifactFile::graph(
            project,
            self.archive.clone(),
            format!("{destination}/documentation.nq"),
            self.snapshot.clone(),
        )?));
        collect_all(work, writer, 4).await
    }
}
