//! A rendered ontology specification, retained as published artifacts of the
//! website that hosts it.
use {
    crate::publication::{
        collect::{
            Collector,
            collect_all,
            published_artifact::PublishedArtifactFile,
        },
        stable_route::PdfRoute,
        writer::GraphWriter,
    },
    anyhow::Result,
    std::{path::PathBuf, sync::Arc},
};

/// The files of one rendered specification, staged until they are retained.
pub(crate) struct RenderedSpecification {
    pub(super) directory: PathBuf,
    pub(super) files:     Vec<String>,
    /// The specification's own documentation graph.
    pub(super) archive:   PathBuf,
    pub(super) _stage:    tempfile::TempDir,
}

impl RenderedSpecification {
    /// Collect every rendered file, and the specification's graph, as
    /// artifacts of `project` beneath `destination`; the PDF edition goes to
    /// `pdf` instead, when the website routes it there.
    pub(crate) async fn retain(
        self,
        project: &str,
        destination: &str,
        pdf: Option<&PdfRoute>,
        writer: &GraphWriter,
    ) -> Result<()> {
        // bounded: the files of one rendered specification.
        let mut work: Vec<Arc<dyn Collector>> = Vec::new();
        for file in &self.files {
            work.push(Arc::new(PublishedArtifactFile::new(
                project,
                self.directory.join(file),
                match pdf {
                    Some(route) if file.ends_with(".pdf") => {
                        route.as_str().to_owned()
                    },
                    _ => format!("{destination}/{file}"),
                },
            )?));
        }
        work.push(Arc::new(PublishedArtifactFile::new(
            project,
            self.archive.clone(),
            format!("{destination}/documentation.nq"),
        )?));
        collect_all(work, writer, 4).await
    }
}
