//! A specification's subject keeps its one home in Data; that page gains a
//! short **Specification** section linking the rendered edition, so the two
//! views of the same ontology point at each other.
use {
    super::model::Specifications,
    crate::publication::{
        core::{
            dataset::identity,
            namespace::term,
            view::RevisionView,
            writer::ContributionStream,
        },
        documentors::support::generated_topic::GeneratedTopics,
    },
    anyhow::Result,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

/// The section follows every topic of the page it joins.
const ORDER: u32 = 999_000;

/// The website page documenting `subject`, and its route.
async fn home(
    view: &RevisionView,
    subject: &NamedNode,
) -> Result<Option<(NamedNode, String)>> {
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT ?page ?route WHERE {{ {} {} {} {} }} ORDER BY ?page LIMIT \
             1",
            view.pattern(
                &format!("?fragment {} {subject}", term("subject")),
                0
            ),
            view.pattern(&format!("?fragment {} ?page", term("partOf")), 1),
            view.pattern(&format!("?page a {}", term("Page")), 2),
            view.pattern(&format!("?page {} ?route", term("route")), 3),
        ))
        .await?;
    let Some(row) = rows.next().await? else {
        return Ok(None)
    };
    match (&row["page"], &row["route"]) {
        (Term::NamedNode(page), Term::Literal(route)) => {
            Ok(Some((page.clone(), route.value().to_owned())))
        },
        _ => Ok(None),
    }
}

/// Add the Specification section to the Data page of every specified
/// subject.
pub(super) async fn write(
    stream: &mut ContributionStream,
    project: &str,
    (view, snapshot): (&RevisionView, &NamedNode),
    specifications: &Specifications,
) -> Result<()> {
    let topics = GeneratedTopics::begin(
        stream,
        project,
        "urn:grapharch:specs-data-links",
        project,
        snapshot,
    )
    .await?;
    for specification in specifications.as_slice() {
        let Some(subject) = &specification.subject else {
            continue
        };
        let Some((page, route)) = home(view, subject).await? else {
            continue
        };
        if view.optional(&page, "specificationRoute").await?.is_some() {
            continue;
        }
        let mut body = String::new();
        for edition in &specification.editions {
            let href = edition.route.href_from(&route);
            body.push_str(&format!(
                "- [{} — {}](<{href}>)\n",
                specification.title.replace(['[', ']'], ""),
                edition.title.replace(['[', ']'], "")
            ));
            retain(stream, &page, &href).await?;
        }
        if body.is_empty() {
            continue;
        }
        topics
            .add(
                stream,
                &page,
                specification.slug.as_str(),
                &format!("## Specification\n\n{body}"),
                ORDER,
            )
            .await?;
    }
    Ok(())
}

/// Register a link to an edition that is published beside the website.
pub(crate) async fn retain(
    stream: &mut ContributionStream,
    page: &NamedNode,
    href: &str,
) -> Result<()> {
    let reference = identity("specs-data-link", &[page.as_str(), href]);
    for (subject, predicate, object) in [
        (
            page.clone(),
            term("reference"),
            Term::from(reference.clone()),
        ),
        (
            reference.clone(),
            NamedNode::new_unchecked("http://purl.org/dc/terms/identifier"),
            Literal::new_simple_literal(href).into(),
        ),
        (
            reference,
            term("url"),
            Literal::new_simple_literal(href).into(),
        ),
    ] {
        stream
            .write(Quad::new(
                subject,
                predicate,
                object,
                GraphName::DefaultGraph,
            ))
            .await?;
    }
    Ok(())
}
