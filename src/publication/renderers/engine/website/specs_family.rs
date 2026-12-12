//! Render the Specs chapter's ontology family cards from its pinned revision.
use {
    crate::publication::{
        core::specs::Specifications,
        renderers::engine::{model::Plan, ontology_card},
    },
    anyhow::Result,
};

pub(super) async fn render(
    plan: &Plan,
    route: &str,
    html: &mut String,
) -> Result<()> {
    let specifications = Specifications::read(&plan.source).await?;
    if specifications.ontology_family() {
        html.push_str("<div class=\"ontology-cards\">");
        for (index, specification) in
            specifications.as_slice().iter().enumerate()
        {
            let counts =
                specification.counts.expect("ontology family has counts");
            html.push_str(&ontology_card::html(
                index,
                &specification.editions[0].route.href_from(route),
                &specification.title,
                specification.description.as_deref().unwrap_or_default(),
                (counts.classes, counts.properties),
            ));
        }
        html.push_str("</div>");
    }
    Ok(())
}
