//! Retain bounded derivation records before disposing of scratch storage.
use {
    super::Adapter,
    crate::publication::core::{
        dataset::{Attempt, original_graph},
        namespace::term,
    },
    anyhow::{Result, ensure},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

pub(super) async fn retain(
    adapter: &Adapter,
    attempt: &Attempt,
    revision: &NamedNode,
    provenance: &NamedNode,
    selected: &GraphName,
) -> Result<()> {
    let mut rows = adapter
        .dataset
        .select(format!(
            "SELECT ?s ?p ?o WHERE {{ GRAPH {} {{ ?s ?p ?o }} }}",
            adapter.graph,
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        ensure!(
            !adapter.cancellation.is_cancelled(),
            "reasoning cancelled while retaining evidence"
        );
        let Term::NamedNode(subject) = &row["s"] else {
            anyhow::bail!("invalid reasoning evidence identity");
        };
        let Term::NamedNode(predicate) = &row["p"] else {
            anyhow::bail!("invalid reasoning evidence predicate");
        };
        let value = row["o"].clone();
        let mut quads = Vec::with_capacity(5); // bounded: one field plus four identity fields.
        let (predicate, value) =
            if ["reasonSubject", "reasonPredicate", "reasonObject"]
                .iter()
                .any(|name| *predicate == term(name))
            {
                let name = if *predicate == term("reasonSubject") {
                    "subject"
                } else if *predicate == term("reasonPredicate") {
                    "predicate"
                } else {
                    "object"
                };
                let Term::Literal(encoded) = value else {
                    anyhow::bail!("invalid encoded reasoning term");
                };
                (
                    NamedNode::new_unchecked(format!(
                        "http://www.w3.org/1999/02/22-rdf-syntax-ns#{name}"
                    )),
                    encoded.value().parse::<Term>()?,
                )
            } else if *predicate == term("reasonOrdinal") {
                let Term::Literal(ordinal) = value else {
                    anyhow::bail!("invalid reasoning ordinal");
                };
                let inferred = ordinal.value().parse::<u64>()? > 0;
                quads.extend([
                Quad::new(
                    subject.clone(),
                    term("reasonRun"),
                    revision.clone(),
                    provenance.clone(),
                ),
                Quad::new(
                    subject.clone(),
                    term("reasonSelectedGraph"),
                    original_graph(selected),
                    provenance.clone(),
                ),
                Quad::new(
                    subject.clone(),
                    NamedNode::new_unchecked(
                        "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
                    ),
                    NamedNode::new_unchecked(
                        "http://www.w3.org/1999/02/22-rdf-syntax-ns#Statement",
                    ),
                    provenance.clone(),
                ),
            ]);
                (
                    term("reasonInferred"),
                    Literal::from(inferred).into(),
                )
            } else {
                (predicate.clone(), value)
            };
        quads.push(Quad::new(
            subject.clone(),
            predicate,
            value,
            provenance.clone(),
        ));
        attempt.push(quads).await?;
    }
    Ok(())
}
