//! Index retained source section roles before deciding their references.
use {
    super::{Catalog, Plan},
    anyhow::{Result, ensure},
    grapharch_core::{namespace::term, repository::topic::Topic},
    oxrdf::Term,
};
pub(super) async fn read(plan: &Plan, catalog: &mut Catalog) -> Result<()> {
    let Some(home) = catalog.pages.values().find(|page| page.route.is_empty())
    else {
        return Ok(())
    };
    let source = home.source.clone();
    let route = catalog.repository.clone();
    let query = format!(
        "SELECT ?topic ?anchor WHERE {{ {} {} {} }}",
        plan.source.pattern(
            &format!("{} {} ?part", home.id, term("repositorySection")),
            0
        ),
        plan.source.pattern(
            &format!("?part {} ?topic", term("repositoryTopic")),
            1
        ),
        plan.source.pattern(
            &format!("?part {} ?anchor", term("headingAnchor")),
            2
        )
    );
    let mut rows = plan.dataset.select(query).await?;
    while let Some(row) = rows.next().await? {
        ensure!(
            catalog.relocated_sections.len() < 64,
            "repository source anchors exceed budget"
        );
        let (Term::NamedNode(topic), Term::Literal(anchor)) =
            (&row["topic"], &row["anchor"])
        else {
            anyhow::bail!(
                "repository section requires an IRI topic and literal anchor"
            )
        };
        let topic = Topic::ALL
            .into_iter()
            .find(|item| term(item.term()) == *topic)
            .ok_or_else(|| {
                anyhow::anyhow!("unsupported repository topic {topic}")
            })?;
        ensure!(
            catalog
                .relocated_sections
                .insert(
                    (source.clone(), anchor.value().into()),
                    route.topic(topic).to_owned()
                )
                .is_none(),
            "duplicate relocated repository source anchor"
        );
    }
    Ok(())
}
