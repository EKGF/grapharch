//! Place retained authored repository pages while preserving their original
//! URLs.
use {
    super::{Area, Catalog, Plan, RepositoryRoute, Topic, term},
    anyhow::{Result, ensure},
    oxrdf::Term,
};

pub(super) async fn read(
    area: &mut Area,
    plan: &Plan,
    catalog: &mut Catalog,
) -> Result<()> {
    let roles = plan.source.pattern(
        &format!("?page {} ?topic", term("repositoryTopic")),
        0,
    );
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT DISTINCT ?page ?topic WHERE {{ {roles} }} ORDER BY ?page"
        ))
        .await?;
    let mut overviews = Vec::new(); // bounded: AUTHORED_MAX_PAGES.
    let mut found = 0;
    while let Some(row) = rows.next().await? {
        found += 1;
        ensure!(
            found <= grapharch_core::AUTHORED_MAX_PAGES,
            "authored repository roles exceed budget"
        );
        let (Term::NamedNode(id), Term::NamedNode(role)) =
            (&row["page"], &row["topic"])
        else {
            anyhow::bail!(
                "authored repository role requires an IRI page and topic"
            );
        };
        let Some(page) = catalog
            .pages
            .get(id.as_str())
            .filter(|page| !page.asset && !page.route.is_empty())
        else {
            continue;
        };
        let topic = Topic::ALL
            .into_iter()
            .chain([Topic::Overview])
            .find(|topic| term(topic.term()) == *role)
            .ok_or_else(|| {
                anyhow::anyhow!("unsupported authored repository role {role}")
            })?;
        if topic == Topic::Overview {
            overviews.push(id.clone());
            continue;
        }
        ensure!(
            area.resources.insert(page.route.clone(), topic).is_none(),
            "multiple repository roles for {}",
            page.route
        );
        catalog.repository_routes.insert(
            id.as_str().into(),
            destination(&area.route, &page.route, topic),
        );
    }
    for id in overviews {
        let about = catalog.page(&id)?;
        let mut children = catalog
            .pages
            .values()
            .filter(|other| {
                other.id != about.id &&
                    !other.asset &&
                    other.route.starts_with(&about.route)
            })
            .peekable();
        if children.peek().is_some() &&
            children.all(|other| area.resources.contains_key(&other.route))
        {
            area.resources.insert(about.route.clone(), Topic::Overview);
            catalog
                .repository_routes
                .insert(id.as_str().into(), area.route.overview().into());
        }
    }
    Ok(())
}

pub(super) fn biography(route: &str, topic: Topic) -> Option<&str> {
    if topic != Topic::Authors {
        return None;
    }
    let (parent, slug) = route.trim_end_matches('/').rsplit_once('/')?;
    matches!(
        parent.rsplit('/').next(),
        Some("author" | "authors")
    )
    .then_some(slug)
}

pub(super) fn destination(
    chapter: &RepositoryRoute,
    route: &str,
    topic: Topic,
) -> String {
    let mut target = chapter.topic(topic).to_owned();
    if let Some(anchor) = biography(route, topic) {
        target.push('#');
        target.push_str(anchor);
    }
    target
}
