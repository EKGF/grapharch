//! Data-element observations organized by their existing RDF identities.
use {
    super::query::{
        CONCEPT,
        DEFINITIONS,
        LABELS,
        {self},
    },
    crate::publication::core::{dataset::Dataset, view::RevisionView},
    anyhow::{Context, Result, ensure},
    oxrdf::{Literal, NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

const MAX_VALUE_BYTES: usize = 16 * 1024;
const MAX_FACT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Graph {
    /// Bounded by the separate element, edge, and retained-fact budgets.
    pub(super) elements:   BTreeMap<NamedNode, BTreeMap<NamedNode, bool>>,
    pub(super) sightings:  BTreeMap<NamedNode, BTreeSet<NamedNode>>,
    pub(super) unresolved: BTreeMap<NamedNode, BTreeSet<NamedNode>>,
    facts:                 BTreeMap<NamedNode, Facts>,
}

#[derive(Default)]
pub(super) struct Facts(BTreeMap<NamedNode, Vec<Term>>);

impl Graph {
    pub(super) async fn read(
        dataset: &Dataset,
        view: &RevisionView,
    ) -> Result<Self> {
        let mut graph = Self::default();
        let mut rows = dataset.select(query::elements(view)).await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                graph.elements.len() < query::MAX_ELEMENTS,
                "Data Elements exceeds {} identified concepts",
                query::MAX_ELEMENTS
            );
            graph
                .elements
                .insert(named(&row["element"])?.clone(), BTreeMap::new());
        }
        graph.read_edges(dataset, view).await?;
        if !graph.is_empty() {
            graph.read_facts(dataset, view).await?;
        }
        Ok(graph)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.unresolved.is_empty()
    }

    async fn read_edges(
        &mut self,
        dataset: &Dataset,
        view: &RevisionView,
    ) -> Result<()> {
        let mut rows = dataset.select(query::manifestations(view)).await?;
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            ensure!(
                count < query::MAX_EDGES,
                "Data Elements exceeds {} manifestation edges",
                query::MAX_EDGES
            );
            count += 1;
            let element = self
                .elements
                .get_mut(named(&row["element"])?)
                .context("manifestation references a missing data element")?;
            let preferred =
                row["preferred"] == Term::Literal(Literal::from(true));
            let entry = element
                .entry(named(&row["manifestation"])?.clone())
                .or_default();
            *entry |= preferred;
        }
        let mut rows = dataset.select(query::sightings(view)).await?;
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            ensure!(
                count < query::MAX_EDGES,
                "Data Elements exceeds {} sighting edges",
                query::MAX_EDGES
            );
            count += 1;
            let sightings =
                if row["resolved"] == Term::Literal(Literal::from(true)) {
                    &mut self.sightings
                } else {
                    &mut self.unresolved
                };
            sightings
                .entry(named(&row["manifestation"])?.clone())
                .or_default()
                .insert(named(&row["sighting"])?.clone());
        }
        Ok(())
    }

    async fn read_facts(
        &mut self,
        dataset: &Dataset,
        view: &RevisionView,
    ) -> Result<()> {
        let mut rows = dataset.select(query::facts(view)).await?;
        let mut count = 0;
        let mut bytes = 0;
        while let Some(row) = rows.next().await? {
            ensure!(
                count < query::MAX_FACTS,
                "Data Elements exceeds {} retained facts",
                query::MAX_FACTS
            );
            count += 1;
            let subject = named(&row["subject"])?;
            let predicate = named(&row["predicate"])?;
            let object = &row["object"];
            let value_bytes = match object {
                Term::NamedNode(value) => value.as_str().len(),
                Term::Literal(value) => {
                    value.value().len() +
                        value.language().map_or(0, str::len) +
                        value.datatype().as_str().len()
                },
                _ => {
                    anyhow::bail!(
                        "data element values must be identified resources or \
                         literals"
                    )
                },
            };
            ensure!(
                value_bytes <= MAX_VALUE_BYTES,
                "data element value exceeds {MAX_VALUE_BYTES} bytes"
            );
            bytes +=
                subject.as_str().len() + predicate.as_str().len() + value_bytes;
            ensure!(
                bytes <= MAX_FACT_BYTES,
                "Data Elements exceeds {MAX_FACT_BYTES} retained fact bytes"
            );
            self.facts
                .entry(subject.clone())
                .or_default()
                .0
                .entry(predicate.clone())
                .or_default()
                .push(object.clone());
        }
        Ok(())
    }

    pub(super) fn label<'a>(&'a self, resource: &'a NamedNode) -> &'a str {
        self.label_if_present(resource)
            .unwrap_or_else(|| resource.as_str())
    }

    pub(super) fn manifestation_title<'a>(
        &'a self,
        resource: &'a NamedNode,
    ) -> &'a str {
        const VALUE: &str =
            "https://ekgf.org/ontology/concept#manifestationValue";
        self.label_if_present(resource)
            .or_else(|| self.facts.get(resource)?.text(&[VALUE]))
            .unwrap_or_else(|| resource.as_str())
    }

    fn label_if_present(&self, resource: &NamedNode) -> Option<&str> {
        self.facts
            .get(resource)
            .and_then(|facts| facts.text(&LABELS))
    }

    pub(super) fn title<'a>(&'a self, element: &'a NamedNode) -> &'a str {
        self.label_if_present(element)
            .or_else(|| {
                self.elements
                    .get(element)?
                    .iter()
                    .filter(|(_, preferred)| **preferred)
                    .find_map(|(term, _)| self.label_if_present(term))
            })
            .unwrap_or_else(|| element.as_str())
    }

    pub(super) fn definition(&self, element: &NamedNode) -> Option<&str> {
        self.facts
            .get(element)
            .and_then(|facts| facts.text(&DEFINITIONS))
    }

    pub(super) fn facts(&self, resource: &NamedNode) -> &Facts {
        static EMPTY: Facts = Facts(BTreeMap::new());
        self.facts.get(resource).unwrap_or(&EMPTY)
    }
}

impl Facts {
    pub(super) fn values(&self, namespace: &str, property: &str) -> &[Term] {
        self.values_at(&format!("{namespace}{property}"))
    }

    fn values_at(&self, predicate: &str) -> &[Term] {
        self.0
            .get(&NamedNode::new_unchecked(predicate))
            .map_or(&[], Vec::as_slice)
    }

    fn text(&self, predicates: &[&str]) -> Option<&str> {
        predicates
            .iter()
            .find_map(|predicate| {
                self.values_at(predicate)
                    .iter()
                    .filter_map(|term| {
                        match term {
                            Term::Literal(value)
                                if !value.value().trim().is_empty() =>
                            {
                                Some(value)
                            },
                            _ => None,
                        }
                    })
                    .min_by_key(|value| {
                        match value.language() {
                            Some(lang)
                                if lang.eq_ignore_ascii_case("en") ||
                                    lang.starts_with("en-") =>
                            {
                                0
                            },
                            None => 1,
                            _ => 2,
                        }
                    })
            })
            .map(Literal::value)
    }

    pub(super) fn location(&self, property: &str) -> Result<Option<&str>> {
        match self.values(CONCEPT, property) {
            [] => Ok(None),
            [Term::Literal(value)] => Ok(Some(value.value())),
            _ => {
                anyhow::bail!(
                    "sighting requires at most one literal {property}"
                )
            },
        }
    }
}

fn named(value: &Term) -> Result<&NamedNode> {
    match value {
        Term::NamedNode(value) => {
            ensure!(
                value.as_str().len() <= MAX_VALUE_BYTES,
                "data element identifier exceeds {MAX_VALUE_BYTES} bytes"
            );
            Ok(value)
        },
        _ => {
            anyhow::bail!("data element and evidence IDs must be RDF resources")
        },
    }
}
