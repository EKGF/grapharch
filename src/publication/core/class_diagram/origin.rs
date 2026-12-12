//! One bounded origin query for all selected diagram facts; assertions win.
use {
    crate::publication::core::{
        dataset::{CONTROL, Dataset},
        namespace::term,
        view::RevisionView,
    },
    anyhow::{Result, ensure},
    oxrdf::Term,
    std::collections::HashSet,
};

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
    let values = facts
        .iter()
        .map(|(_, s, p, o)| format!("({s} {p} {o})"))
        .collect::<Vec<_>>()
        .join(" "); // bounded: ninety-six selected facts.
    let derived = view.pattern("?s ?p ?o", 60);
    let asserted = view.pattern("?s ?p ?o", 61);
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?s ?p ?o WHERE {{ VALUES (?s ?p ?o) {{ {values} \
             }} {derived} GRAPH <{CONTROL}> {{ {} ?_attempt60 {} \"reason\" \
             }} FILTER NOT EXISTS {{ {asserted} GRAPH <{CONTROL}> {{ {} \
             ?_attempt61 {} \"collect\" }} }} }} LIMIT 97",
            Dataset::logical_attempt(60),
            term("stage"),
            Dataset::logical_attempt(61),
            term("stage"),
        ))
        .await?;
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
