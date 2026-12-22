//! The facts one documented term states, as many as one topic can hold.
use {
    anyhow::Result,
    grapharch_core::{
        anonymous_order::{AnonymousOrder, MAX_FACTS},
        dataset::Dataset,
        namespace::RDF_TYPE,
        view::RevisionView,
    },
    grapharch_documentor_support::description::{
        MARKDOWN,
        SOURCE_DESCRIPTIONS,
    },
    oxrdf::{NamedNode, Term},
};

/// Predicates that name, type or define a term, kept before all others.
const NAMING: [&str; 7] = [
    RDF_TYPE,
    MARKDOWN,
    "http://www.w3.org/2000/01/rdf-schema#label",
    "http://www.w3.org/2000/01/rdf-schema#isDefinedBy",
    "http://www.w3.org/2004/02/skos/core#prefLabel",
    "http://www.w3.org/ns/shacl#name",
    "http://purl.org/dc/terms/title",
];

/// The facts of one term, in presentation order.
pub(crate) struct TermFacts {
    // bounded: MAX_FACTS.
    pub(crate) kept:   Vec<(NamedNode, Term)>,
    /// Every distinct fact the term states, kept or not.
    pub(crate) stated: usize,
}

impl TermFacts {
    /// Read the facts of `subject`: all of them up to `MAX_FACTS`; beyond
    /// that its names, types and definitions first, then the others in
    /// predicate order. An anonymous value too large to describe is left
    /// out. What is left out is counted.
    pub(crate) async fn read(
        dataset: &Dataset,
        view: &RevisionView,
        subject: &NamedNode,
    ) -> Result<Self> {
        let pattern = view.pattern(&format!("{subject} ?predicate ?object"), 0);
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?predicate ?object WHERE {{ {pattern} }} \
                 ORDER BY ?predicate ?object"
            ))
            .await?;
        let mut stated = 0;
        let mut naming = Vec::new(); // bounded: MAX_FACTS.
        let mut others = Vec::new(); // bounded: MAX_FACTS.
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(predicate) = &row["predicate"] else {
                anyhow::bail!("term predicate must be an IRI")
            };
            stated += 1;
            let kept = if Self::names(predicate) {
                &mut naming
            } else {
                &mut others
            };
            if kept.len() < MAX_FACTS {
                kept.push((predicate.clone(), row["object"].clone()));
            }
        }
        others.truncate(MAX_FACTS - naming.len());
        naming.append(&mut others);
        // The arrangement sorts by predicate again; its sort is stable, so
        // values keep the order they were read in.
        let kept = AnonymousOrder::new(dataset, view)
            .arrange_describable(naming)
            .await?;
        Ok(Self { kept, stated })
    }

    fn names(predicate: &NamedNode) -> bool {
        NAMING.contains(&predicate.as_str()) ||
            SOURCE_DESCRIPTIONS.contains(&predicate.as_str())
    }
}
