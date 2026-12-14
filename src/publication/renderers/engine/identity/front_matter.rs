//! The publication identity block of a PDF edition's front matter.
use {
    super::{super::model::Plan, metadata},
    anyhow::Result,
};

/// The status, metadata and copyright of the specification header, converted
/// to Typst for a PDF edition's front matter.
pub(in crate::publication::renderers) async fn pdf_metadata(
    plan: &Plan,
    diagnostics: &[crate::publication::core::diagnostics::Diagnostic],
) -> Result<String> {
    let header = metadata::header(plan).await?;
    let document = scraper::Html::parse_fragment(&header.html);
    let mut html = String::new();
    for part in document.select(
        &scraper::Selector::parse(
            ".publication-status,.publication-metadata,.copyright",
        )
        .unwrap(),
    ) {
        html.push_str(&part.html());
    }
    super::super::native_typst::NativeTypst::new(diagnostics, plan.conformance)
        .convert(&html)
}
