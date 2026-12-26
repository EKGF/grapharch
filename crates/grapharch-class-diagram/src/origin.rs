//! One bounded origin query for all selected diagram facts; assertions win.
use {
    anyhow::{Result, ensure},
    grapharch_core::{
        dataset::{Dataset, Stage},
        view::RevisionView,
    },
    oxrdf::Term,
    std::collections::HashSet,
};

/// The facts that reasoning derived and no source asserts.
pub(crate) fn query(
    view: &RevisionView,
    facts: &[(usize, Term, Term, Term)],
) -> String {
    let values = facts
        .iter()
        .map(|(_, s, p, o)| format!("({s} {p} {o})"))
        .collect::<Vec<_>>()
        .join(" "); // bounded: ninety-six selected facts.
    let derived = view.pattern("?s ?p ?o", 60);
    let asserted = view.pattern("?s ?p ?o", 61);
    format!(
        "SELECT DISTINCT ?s ?p ?o WHERE {{ VALUES (?s ?p ?o) {{ {values} }} \
         {derived} {} FILTER NOT EXISTS {{ {asserted} {} }} }} LIMIT 97",
        Dataset::logical_stage(Stage::Reason, 60),
        Dataset::logical_stage(Stage::Collect, 61),
    )
}

pub(super) async fn inferred(
    view: &RevisionView,
    facts: &[(usize, Term, Term, Term)],
) -> Result<HashSet<[Term; 3]>> {
    ensure!(
        facts.len() <= 96,
        "diagram origin exceeds fact budget"
    );
    if facts.is_empty() {
        return Ok(HashSet::new());
    }
    let mut rows = view.dataset().select(query(view, facts)).await?;
    let mut result = HashSet::new(); // bounded: selected fact identities only.
    while let Some(row) = rows.next().await? {
        ensure!(
            result.len() < 96,
            "diagram origin exceeds fact budget"
        );
        result.insert([row["s"].clone(), row["p"].clone(), row["o"].clone()]);
    }
    Ok(result)
}
