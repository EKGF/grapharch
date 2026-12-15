//! The renderer suites that write a publication of one document: the HTML,
//! Specification and PDF suites. A specification also writes the Typst source
//! of its companion PDF edition beside its HTML.
use {
    super::suite::RendererSuite,
    anyhow::Result,
    grapharch_core::{definitions::Renderer, diagnostics::Diagnostic},
    grapharch_render_engine::model::Plan,
    grapharch_renderers_html as html,
    grapharch_renderers_pdf as pdf,
    grapharch_renderers_specification as specification,
    std::path::Path,
};

impl RendererSuite {
    /// Write the one document of `plan` into `stage`, returning the issues
    /// it records.
    pub async fn write_document(
        plan: &Plan,
        stage: &Path,
    ) -> Result<(Vec<Diagnostic>, Vec<String>)> {
        match plan.renderer {
            Renderer::Typst => {
                pdf::write(plan, stage, &plan.quality, None).await?;
                Ok((plan.quality.clone(), Vec::new()))
            },
            Renderer::Specification => {
                let (diagnostics, files) =
                    specification::write(plan, stage).await?;
                pdf::write(plan, stage, &diagnostics, None).await?;
                Ok((diagnostics, files))
            },
            _ => Ok((html::write(plan, stage).await?, Vec::new())),
        }
    }
}
