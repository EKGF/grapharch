//! Render publication credits and repository contributions from retained facts.
use {
    super::{Area, Topic},
    crate::publication::{
        core::namespace::term,
        renderers::engine::{markup::html_escape as esc, model::Plan, people},
    },
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

pub(super) async fn add(
    plan: &Plan,
    area: &mut Area,
    repository: Option<&str>,
) -> Result<()> {
    let mut authors = credits(plan, "author").await?;
    let mut contributors = credits(plan, "contributor").await?;
    let view = &plan.source;
    let targets = view.pattern(
        &format!("{} {} ?target", plan.project, term("target")),
        0,
    );
    let authored =
        view.pattern(&format!("?target {} ?person", term("author")), 1);
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT DISTINCT ?person WHERE {{ {targets} {authored} }} ORDER \
             BY ?person LIMIT 257"
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        ensure!(
            authors.len() < 256,
            "repository author credits exceed budget"
        );
        let Term::NamedNode(person) = &row["person"] else {
            anyhow::bail!("publication author must be an IRI");
        };
        if !authors.contains_key(person) {
            authors.insert(person.clone(), name(plan, person).await?);
        }
    }

    if let Some(repository) = repository {
        let repository = NamedNode::new(repository)?;
        let contributions = view.pattern(
            &format!("?activity a {} ; {} {repository} ; <http://www.w3.org/ns/prov#agent> ?person",
                term("RepositoryContribution"), term("contributionTo")),
            0,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?person WHERE {{ {contributions} }} ORDER BY \
                 ?person LIMIT 257"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                contributors.len() < 256,
                "repository contributor credits exceed budget"
            );
            let Term::NamedNode(person) = &row["person"] else {
                anyhow::bail!("repository contributor must be an IRI");
            };
            if !contributors.contains_key(person) {
                contributors.insert(person.clone(), name(plan, person).await?);
            }
        }
    }

    for (topic, names) in [
        (Topic::Authors, authors),
        (Topic::Contributors, contributors),
    ] {
        let mut items = String::new();
        let existing = area.bodies.get(&topic).map_or("", String::as_str);
        let document = scraper::Html::parse_fragment(existing);
        // Bounded by the authored topic's 1 MiB body.
        let credited: std::collections::BTreeSet<_> = document
            .root_element()
            .text()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .collect();
        for (person, name) in names {
            if credited.contains(name.as_str()) {
                continue;
            }
            let label = esc(&name);
            let href = person.as_str();
            if url::Url::parse(href)
                .is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
            {
                items.push_str(&format!(
                    "<li><a href=\"{}\">{label}</a></li>",
                    esc(href)
                ));
            } else {
                items.push_str(&format!("<li>{label}</li>"));
            }
        }
        if !items.is_empty() {
            area.append(topic, &format!("<ul>{items}</ul>"))?;
        }
    }
    Ok(())
}

async fn credits(
    plan: &Plan,
    role: &str,
) -> Result<BTreeMap<NamedNode, String>> {
    Ok(people::read(plan, role)
        .await?
        .into_iter()
        .map(|person| (person.id, person.name))
        .collect())
}

async fn name(plan: &Plan, person: &NamedNode) -> Result<String> {
    crate::publication::renderers::engine::specification::metadata::explicit_title(
        plan, person,
    )
    .await
}
