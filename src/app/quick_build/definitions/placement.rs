//! Where each rendered specification target lands in the website.
use {
    super::{build::SpecificationBuild, project::DefinedTarget},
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
    /// Place the specification edition at `spec/<slug>/`, or
    /// `spec/<slug>/<version>/` for a version build, and every other target
    /// beneath it at its declared destination, except that a target declared
    /// beneath the project's own website keeps its declared place relative
    /// to that website.
    pub(in crate::app::quick_build) async fn place(
        build: SpecificationBuild,
        slug: String,
    ) -> Result<Self> {
        let site = build.project.site().map(|site| site.destination.clone());
        let dataset = build.dataset.open().await?;
        let mut targets = Vec::new();
        let mut edition_placed = false;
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
                .find(|target| target.iri == iri)
                .with_context(|| format!("plan target {iri} is not declared"))?
                .clone();
            let version = build
                .version
                .as_ref()
                .map(|version| format!("{}/", version.slug()))
                .unwrap_or_default();
            let mut kept = false;
            let folder = match site.as_deref().and_then(|site| {
                target.destination.strip_prefix(site)?.strip_prefix('/')
            }) {
                Some(within) if build.version.is_none() => {
                    kept = true;
                    format!("{}/", within.trim_end_matches('/'))
                },
                _ if !edition_placed &&
                    matches!(
                        target.renderer,
                        Renderer::Specification | Renderer::SpecificationPages
                    ) =>
                {
                    edition_placed = true;
                    format!("{SPECS_FOLDER}{slug}/{version}")
                },
                _ => {
                    format!(
                        "{SPECS_FOLDER}{slug}/{version}{}/",
                        target.destination.trim_end_matches('/')
                    )
                },
            };
            targets.push(PlacedTarget {
                plan: plan.clone(),
                route: EditionRoute::try_new(&folder).with_context(|| {
                    format!(
                        "place {} of {}",
                        target.iri, build.project.relative
                    )
                })?,
                target,
                kept,
            });
        }
        let mut placed = Self { build, slug, targets, outline: None };
        if let Some(edition) = placed.edition() {
            let outline = edition_outline(
                dataset,
                edition.plan.clone(),
                edition.target.renderer == Renderer::SpecificationPages,
            )
            .await?;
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
