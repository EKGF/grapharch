//! Where each rendered specification target lands in the website.
use {
    super::{
        aliases::AliasedPage,
        build::SpecificationBuild,
        places::TargetPlace,
        project::DefinedTarget,
    },
    anyhow::{Context, Result},
    grapharch_core::{
        definitions::Renderer,
        resolved_plan::ResolvedPlan,
        specs::EditionRoute,
        view::RevisionView,
    },
    grapharch_renderers_specification::{EditionOutline, edition_outline},
    oxrdf::{NamedNode, Term},
};

/// The website folder of the Specs chapter's published editions.
pub(in crate::app::quick_build) const SPECS_FOLDER: &str =
    grapharch_core::stable_route::SPECIFICATIONS;

/// A collected specification build and the website folder of each target.
pub(in crate::app::quick_build) struct PlacedBuild {
    pub(in crate::app::quick_build) build:   SpecificationBuild,
    pub(in crate::app::quick_build) slug:    String,
    // bounded: the project's capped targets.
    pub(in crate::app::quick_build) targets: Vec<PlacedTarget>,
    /// The title and pages of the edition, when a target renders one.
    pub(in crate::app::quick_build) outline: Option<EditionOutline>,
    /// The edition's pages of ontologies with a `ga:routeAlias`.
    // bounded: read with a limit.
    pub(super) pages: Vec<AliasedPage>,
}

/// One rendered target and its website folder.
pub(in crate::app::quick_build) struct PlacedTarget {
    pub(in crate::app::quick_build) plan:   ResolvedPlan,
    pub(in crate::app::quick_build) target: DefinedTarget,
    pub(in crate::app::quick_build) route:  EditionRoute,
    /// The target keeps its declared place beneath the project's website,
    /// which the generated site stands for.
    pub(in crate::app::quick_build) kept:   bool,
}

impl PlacedBuild {
    /// The built targets in the folders that `places` gives them.
    pub(super) async fn place(
        build: SpecificationBuild,
        slug: String,
        places: &[TargetPlace],
    ) -> Result<Self> {
        let dataset = build.dataset.open().await?;
        let mut targets = Vec::new();
        for plan in &build.plans {
            let view =
                RevisionView::new(dataset.clone(), plan.snapshot.clone());
            let Term::NamedNode(iri) = view
                .optional(&plan.id, "target")
                .await?
                .context("a plan names its target")?
            else {
                anyhow::bail!("a plan's target must be an IRI")
            };
            let target = build
                .project
                .targets
                .iter()
                .find(|target| target.iri == iri);
            let place = places.iter().find(|place| place.target == iri);
            let (Some(target), Some(place)) = (target, place) else {
                anyhow::bail!("plan target {iri} is not declared")
            };
            targets.push(PlacedTarget {
                plan:   plan.clone(),
                target: target.clone(),
                route:  place.route.clone(),
                kept:   place.kept,
            });
        }
        let mut placed = Self {
            build,
            slug,
            targets,
            outline: None,
            pages: Vec::new(),
        };
        if let Some(edition) = placed.edition() {
            // The plan's own snapshot has only the plan; what the sources
            // state is in the revision that it was made from.
            let plan = RevisionView::new(
                dataset.clone(),
                edition.plan.snapshot.clone(),
            );
            let view = RevisionView::new(
                dataset.clone(),
                plan.node(&edition.plan.id, "inputRevision").await?,
            );
            let outline = edition_outline(
                dataset,
                edition.plan.clone(),
                edition.target.renderer == Renderer::SpecificationPages,
            )
            .await?;
            placed.pages = AliasedPage::read(&view, &outline).await?;
            placed.outline = Some(outline);
        }
        Ok(placed)
    }

    /// The target whose HTML is the specification edition: the first
    /// specification or specification-pages target.
    pub(in crate::app::quick_build) fn edition(&self) -> Option<&PlacedTarget> {
        self.targets.iter().find(|placed| {
            matches!(
                placed.target.renderer,
                Renderer::Specification | Renderer::SpecificationPages
            )
        })
    }

    /// Keep the collected dataset in a file until it is rendered.
    pub(super) async fn release(&mut self) -> Result<()> {
        self.build.dataset.release().await
    }

    pub(in crate::app::quick_build) fn project(&self) -> &NamedNode {
        &self.build.project.iri
    }
}
