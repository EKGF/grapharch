//! The pinned plan of an RDF renderer target: its definition bound to one
//! validated revision, without a scope or profile.
use {
    crate::publication::{
        core::{
            dataset::{Dataset, identity},
            definitions::Renderer,
            resolved_plan::ResolvedPlan,
            target_links::TargetLinks,
            validated_revision::ValidatedRevision,
            view::RevisionView,
        },
        renderers::engine::job_subject::JobSubject,
    },
    anyhow::{Result, ensure},
};

pub(in crate::publication::renderers) struct RdfPlan {
    pub subject:     JobSubject,
    /// The validated revision the plan pins.
    pub source:      RevisionView,
    pub destination: String,
    pub targets:     TargetLinks,
}

impl RdfPlan {
    pub(in crate::publication::renderers) async fn read(
        dataset: Dataset,
        handle: ResolvedPlan,
    ) -> Result<Self> {
        let view = RevisionView::new(dataset.clone(), handle.snapshot.clone());
        ensure!(
            view.has_type(&handle.id, "Plan").await?,
            "missing publication plan {}",
            handle.id
        );
        let project = view.node(&handle.id, "project").await?;
        let target = view.node(&handle.id, "target").await?;
        let revision = view.node(&handle.id, "inputRevision").await?;
        ValidatedRevision::new(dataset.clone())
            .require(project.as_str(), &revision)
            .await?;
        ensure!(
            handle.id ==
                identity("publication-plan", &[
                    project.as_str(),
                    target.as_str(),
                    revision.as_str()
                ]),
            "publication plan identity disagrees with its provenance"
        );
        let source = RevisionView::new(dataset.clone(), revision.clone());
        let renderer = view.renderer(&handle.id).await?;
        let destination = view.text(&handle.id, "destination").await?;
        ensure!(
            renderer == Renderer::Rdf &&
                source.renderer(&target).await? == renderer &&
                source.text(&target, "destination").await? == destination,
            "plan does not match its pinned target definition"
        );
        let targets =
            TargetLinks::read(&dataset, &source, &project, &target, None)
                .await?;
        Ok(Self {
            subject: JobSubject {
                dataset,
                handle,
                project,
                target,
                revision,
                renderer,
            },
            source,
            destination,
            targets,
        })
    }
}
