//! Publication version pages are generated from retained inventory assertions.
use {
    anyhow::Result,
    async_trait::async_trait,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        dataset::{Dataset, Stage},
        documentor::Documentor,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::NamedNode,
};

mod page;
use {
    grapharch_core::publication_inventory::model,
    model::{Inventory, configured_job},
};

/// Writes the version page of a project's publication inventory, if it
/// configures one.
pub struct PublicationInventoryDocumentor<'a> {
    dataset: &'a Dataset,
    pages:   &'a dyn GeneratedMarkdown,
    project: &'a str,
}

impl<'a> PublicationInventoryDocumentor<'a> {
    /// Document `project` from what `dataset` holds, writing pages with
    /// `pages`.
    pub fn new(
        dataset: &'a Dataset,
        pages: &'a dyn GeneratedMarkdown,
        project: &'a str,
    ) -> Self {
        Self { dataset, pages, project }
    }
}

#[async_trait]
impl Documentor for PublicationInventoryDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, pages, project } = *self;
        let snapshot = dataset.snapshot_document_input_for(project).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let Some(job) =
            configured_job(dataset, &view, &NamedNode::new(project)?).await?
        else {
            return Ok(())
        };
        let inventory = Inventory::read(dataset, &view, &job.subject).await?;
        let description = match view
            .optional_by(
                &job.page,
                &NamedNode::new("http://purl.org/dc/terms/description")?,
            )
            .await?
        {
            None => None,
            Some(oxrdf::Term::Literal(value)) => Some(value.value().to_owned()),
            Some(_) => {
                anyhow::bail!("inventory page description must be a literal")
            },
        };
        let body = page::VersionPage {
            job:         &job,
            description: description.as_deref(),
            versions:    &inventory.versions,
            site:        inventory.site.as_deref(),
        }
        .markdown()?;
        let revision = format!("publication-inventory-v1:{snapshot}");
        let page = pages.page(project, job.id.as_str(), GeneratedPage {
            source: job.subject.as_str(),
            id: &job.page,
            path: &job.path,
            title: &job.title,
            route: &job.route,
            body,
            revision: revision.clone(),
        })?;
        let mut stream = writer
            .begin_stage(
                project,
                job.id.as_str(),
                job.subject.as_str(),
                &revision,
                Stage::Document,
            )
            .await?;
        if let Err(error) = page.produce(&mut stream).await {
            stream.abort().await?;
            return Err(error);
        }
        // Retain explicitly assembled sibling routes as graph-owned link
        // targets. They are not Markdown pages in this website target's own
        // scope.
        for version in &inventory.versions {
            if let Some(route) = &version.route {
                let reference =
                    grapharch_core::dataset::identity("publication-route", &[
                        job.page.as_str(),
                        route,
                    ]);
                for (subject, predicate, object) in [
                    (
                        job.page.clone(),
                        grapharch_core::namespace::term("reference"),
                        oxrdf::Term::NamedNode(reference.clone()),
                    ),
                    (
                        reference.clone(),
                        NamedNode::new("http://purl.org/dc/terms/identifier")?,
                        oxrdf::Literal::new_simple_literal(route).into(),
                    ),
                    (
                        reference,
                        grapharch_core::namespace::term("url"),
                        oxrdf::Literal::new_simple_literal(route).into(),
                    ),
                ] {
                    stream
                        .write(oxrdf::Quad::new(
                            subject,
                            predicate,
                            object,
                            oxrdf::GraphName::DefaultGraph,
                        ))
                        .await?;
                }
            }
        }
        stream.complete().await?;
        Ok(())
    }
}
