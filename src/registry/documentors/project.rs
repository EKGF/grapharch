//! The documentors GraphArch runs for every project, without configuration.
use {
    anyhow::Result,
    grapharch_collectors_markdown::GeneratedMarkdownFiles,
    grapharch_core::{
        chapter::{ChapterIri, OmittedChapters},
        dataset::Dataset,
        documentor::Documentor,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentors_diagram::{
        FletcherDocumentor,
        MermaidDocumentor,
        PlantUmlDocumentor,
    },
    grapharch_documentors_inventory::PublicationInventoryDocumentor,
    grapharch_documentors_pages::{
        ChapterLandingDocumentor,
        CodePagesDocumentor,
        DatasetPagesDocumentor,
        SchemaPagesDocumentor,
        SpecificationListDocumentor,
        file_homes::FileHomes,
    },
    grapharch_documentors_use_cases::{
        AuthoredUseCaseDocumentor,
        PackagesDocumentor,
        UseCasePagesDocumentor,
    },
    oxrdf::NamedNode,
};

/// A documentor that needs no configuration: it documents what it finds
/// collected, and nothing when there is nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectDocumentor {
    PlantUml,
    Fletcher,
    AuthoredUseCases,
    CodePages,
    PublicationInventory,
    Mermaid,
    UseCasePages,
    Packages,
    SchemaPages,
    DatasetPages,
    SpecificationList,
    ChapterLandings,
}

impl ProjectDocumentor {
    /// The documentors that write the generated pages of a website. Each may
    /// link to, or count, the pages of those before it: Datasets links the
    /// home of a schema file, and the landing pages count every section.
    /// Packages writes no page: it decides what is in each package of a use
    /// case.
    pub const WEBSITE_PAGES: [Self; 9] = [
        Self::CodePages,
        Self::PublicationInventory,
        Self::Mermaid,
        Self::UseCasePages,
        Self::Packages,
        Self::SchemaPages,
        Self::DatasetPages,
        Self::SpecificationList,
        Self::ChapterLandings,
    ];
}

/// Runs the documentors of one project.
pub struct ProjectDocumentors<'a> {
    dataset: &'a Dataset,
    project: &'a NamedNode,
}

impl<'a> ProjectDocumentors<'a> {
    pub fn new(dataset: &'a Dataset, project: &'a NamedNode) -> Self {
        Self { dataset, project }
    }

    /// Write every generated page of the website `target`, one documentor
    /// after the other.
    pub async fn document_website(
        &self,
        target: &NamedNode,
        writer: &GraphWriter,
    ) -> Result<()> {
        let (omitted, _) = OmittedChapters::of_target(
            &RevisionView::new(
                self.dataset.clone(),
                self.dataset
                    .snapshot_collected_for(self.project.as_str())
                    .await?,
            ),
            target,
        )
        .await?;
        for documentor in ProjectDocumentor::WEBSITE_PAGES {
            // A profile that omits Code keeps the repository facts for
            // Repository, but no Code pages are written from them.
            if documentor == ProjectDocumentor::CodePages &&
                !omitted.shows(&ChapterIri::code())
            {
                continue;
            }
            self.run(documentor, &omitted, writer).await?;
            if documentor == ProjectDocumentor::DatasetPages {
                // Every collected file has its home now.
                FileHomes::verify(&RevisionView::new(
                    self.dataset.clone(),
                    self.dataset.snapshot_for(self.project.as_str()).await?,
                ))
                .await?;
            }
        }
        Ok(())
    }

    /// Run one documentor for a project that omits no chapter.
    pub async fn document(
        &self,
        documentor: ProjectDocumentor,
        writer: &GraphWriter,
    ) -> Result<()> {
        self.run(documentor, &OmittedChapters::default(), writer)
            .await
    }

    async fn run(
        &self,
        documentor: ProjectDocumentor,
        omitted: &OmittedChapters,
        writer: &GraphWriter,
    ) -> Result<()> {
        self.documentor(documentor, omitted)
            .await?
            .document(writer)
            .await
    }

    /// The documentor of the suite that implements `documentor`.
    async fn documentor(
        &self,
        documentor: ProjectDocumentor,
        omitted: &OmittedChapters,
    ) -> Result<Box<dyn Documentor + 'a>> {
        let (dataset, id) = (self.dataset, self.project);
        let project = id.as_str();
        let pages = &GeneratedMarkdownFiles;
        Ok(match documentor {
            ProjectDocumentor::PlantUml => {
                Box::new(PlantUmlDocumentor::new(dataset, project))
            },
            ProjectDocumentor::Fletcher => {
                Box::new(FletcherDocumentor::new(dataset, project))
            },
            ProjectDocumentor::AuthoredUseCases => {
                Box::new(AuthoredUseCaseDocumentor::new(dataset, project))
            },
            ProjectDocumentor::CodePages => {
                Box::new(CodePagesDocumentor::new(dataset, pages, id))
            },
            ProjectDocumentor::PublicationInventory => {
                Box::new(PublicationInventoryDocumentor::new(
                    dataset, pages, project,
                ))
            },
            ProjectDocumentor::Mermaid => {
                Box::new(MermaidDocumentor::new(
                    dataset.clone(),
                    dataset.snapshot_collected_for(project).await?,
                    project,
                )?)
            },
            // Data elements have pages whether or not the website shows use
            // cases.
            ProjectDocumentor::UseCasePages => {
                Box::new(UseCasePagesDocumentor::new(
                    dataset,
                    pages,
                    project,
                    omitted.shows(&ChapterIri::use_cases()),
                ))
            },
            ProjectDocumentor::Packages => {
                Box::new(PackagesDocumentor::new(dataset, project))
            },
            ProjectDocumentor::SchemaPages => {
                Box::new(SchemaPagesDocumentor::new(
                    dataset, pages, project,
                ))
            },
            ProjectDocumentor::DatasetPages => {
                Box::new(DatasetPagesDocumentor::new(
                    dataset,
                    pages,
                    project,
                    omitted.shows(&ChapterIri::use_cases()),
                ))
            },
            ProjectDocumentor::SpecificationList => {
                Box::new(SpecificationListDocumentor::new(
                    dataset, pages, project,
                ))
            },
            ProjectDocumentor::ChapterLandings => {
                Box::new(ChapterLandingDocumentor::new(
                    dataset, pages, project,
                ))
            },
        })
    }
}
