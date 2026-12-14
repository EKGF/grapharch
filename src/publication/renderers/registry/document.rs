//! The renderer suites that write a publication of one document: the HTML,
//! Specification and PDF suites. A specification also writes the Typst source
//! of its companion PDF edition beside its HTML.
use {
    super::suite::RendererSuite,
    crate::publication::{
        core::{definitions::Renderer, diagnostics::Diagnostic},
        renderers::{engine::model::Plan, html, pdf, specification},
    },
    anyhow::Result,
    std::path::Path,
};

impl RendererSuite {
    /// Write the one document of `plan` into `stage`, returning the issues
    /// it records.
    pub(in crate::publication::renderers) async fn write_document(
        plan: &Plan,
        stage: &Path,
    ) -> Result<Vec<Diagnostic>> {
        match plan.renderer {
            Renderer::Typst => {
                pdf::write(plan, stage, &plan.quality, None).await?;
                Ok(plan.quality.clone())
            },
            Renderer::Specification => {
                let diagnostics = specification::write(plan, stage).await?;
                pdf::write(plan, stage, &diagnostics, None).await?;
                Ok(diagnostics)
            },
            _ => html::write(plan, stage).await,
        }
    }
}
