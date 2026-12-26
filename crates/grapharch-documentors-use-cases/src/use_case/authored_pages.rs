//! Publication-neutral source subject bindings used by native diagram links.
use {
    anyhow::{Result, ensure},
    grapharch_core::{dataset::Dataset, namespace::term, view::RevisionView},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};
pub(super) struct Page {
    pub id:    NamedNode,
    pub route: String,
}
/// The authored use cases, with their pages.
#[derive(Default)]
pub(super) struct AuthoredPages {
    // bounded: at most 256 explicitly collected authored use cases.
    pub published: BTreeMap<NamedNode, Page>,
    /// The files of the use cases whose page the website does not have.
    // bounded: as above.
    pub missing: BTreeMap<NamedNode, String>,
}
pub(super) async fn read(
    dataset: &Dataset,
    view: &RevisionView,
) -> Result<AuthoredPages> {
    let facts = view.pattern(
        &format!(
            "?subject a <{}UseCase> ; {} ?path",
            super::model::UC,
            term("sourcePath")
        ),
        0,
    );
    let pages = view.pattern(
        &format!(
            "?page a {} ; {} ?path ; {} ?route",
            term("Page"),
            term("sourcePath"),
            term("route")
        ),
        1,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?subject ?path ?page ?route WHERE {{ {facts} \
             OPTIONAL {{ {pages} }} }} ORDER BY ?subject LIMIT 257"
        ))
        .await?;
    let mut result = AuthoredPages::default();
    while let Some(row) = rows.next().await? {
        ensure!(
            result.published.len() + result.missing.len() < 256,
            "authored use-case page bindings exceed 256 entries"
        );
        let (Term::NamedNode(subject), Term::Literal(path)) =
            (&row["subject"], &row["path"])
        else {
            anyhow::bail!("invalid authored use-case source binding")
        };
        let (Some(Term::NamedNode(page)), Some(Term::Literal(route))) =
            (row.get("page"), row.get("route"))
        else {
            result
                .missing
                .insert(subject.clone(), path.value().to_owned());
            continue;
        };
        ensure!(
            result
                .published
                .insert(subject.clone(), Page {
                    id:    page.clone(),
                    route: route.value().into(),
                })
                .is_none(),
            "ambiguous authored use-case page: {subject}"
        );
    }
    Ok(result)
}
