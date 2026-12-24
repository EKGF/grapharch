//! Data-element observations organized by their existing RDF identities.
//! What a website has no room for is left out and named, never a failure.
use {
    super::query::{
        DATA_ELEMENT_NS,
        LABELS,
        {self},
    },
    anyhow::{Result, ensure},
    grapharch_core::{dataset::Dataset, view::RevisionView},
    oxrdf::{Literal, NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

const MAX_VALUE_BYTES: usize = 16 * 1024;
const MAX_FACT_BYTES: usize = 64 * 1024 * 1024;

#[derive(Default)]
pub(in super::super) struct Graph {
    /// Bounded by the separate element, edge, and retained-fact budgets.
    elements:              BTreeSet<NamedNode>,
    manifestations:        BTreeMap<NamedNode, BTreeSet<NamedNode>>,
    sightings:             BTreeMap<NamedNode, BTreeSet<NamedNode>>,
    pub(super) unresolved: BTreeMap<NamedNode, BTreeSet<NamedNode>>,
    facts:                 BTreeMap<NamedNode, Facts>,
    /// What the website has no room for, once for each limit.
    // bounded: the limits, and the values above MAX_VALUE_BYTES of
    // MAX_FACTS statements.
    left_out: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct Facts(BTreeMap<NamedNode, Vec<Term>>);

impl Graph {
    pub(in super::super) async fn read(
        dataset: &Dataset,
        view: &RevisionView,
    ) -> Result<Self> {
        let mut graph = Self::default();
        let mut rows = dataset.select(query::elements(view)).await?;
        while let Some(row) = rows.next().await? {
            if graph.elements.len() == query::MAX_ELEMENTS {
                graph.leave_out("data elements", query::MAX_ELEMENTS);
                break;
            }
            graph.elements.insert(named(&row["element"])?.clone());
        }
        graph.read_edges(dataset, view).await?;
        if !graph.is_empty() {
            graph.read_facts(dataset, view).await?;
        }
        Ok(graph)
    }

    pub(in super::super) fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.unresolved.is_empty()
    }

    fn leave_out(&mut self, what: &str, limit: usize) {
        self.left_out.insert(format!(
            "the website documents the first {limit} {what}, in the order of \
             their IRIs, and no others"
        ));
    }

    /// What the website has no room for, in words.
    pub(in super::super) fn left_out(&self) -> impl Iterator<Item = &str> {
        self.left_out.iter().map(String::as_str)
    }

    /// The declared data elements, in IRI order.
    pub(in super::super) fn elements(
        &self,
    ) -> impl Iterator<Item = &NamedNode> {
        self.elements.iter()
    }

    pub(in super::super) fn manifestations(
        &self,
        element: &NamedNode,
    ) -> impl Iterator<Item = &NamedNode> {
        self.manifestations.get(element).into_iter().flatten()
    }

    /// Each sighting of `element`, with the manifestation that was seen.
    pub(in super::super) fn sightings_of(
        &self,
        element: &NamedNode,
    ) -> impl Iterator<Item = (&NamedNode, &NamedNode)> {
        self.manifestations(element).flat_map(|manifestation| {
            self.sightings
                .get(manifestation)
                .into_iter()
                .flatten()
                .map(move |sighting| (manifestation, sighting))
        })
    }

    async fn read_edges(
        &mut self,
        dataset: &Dataset,
        view: &RevisionView,
    ) -> Result<()> {
        let mut rows = dataset.select(query::manifestations(view)).await?;
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            if count == query::MAX_EDGES {
                self.leave_out(
                    "links to manifestations of data elements",
                    query::MAX_EDGES,
                );
                break;
            }
            count += 1;
            let element = named(&row["element"])?;
            if self.elements.contains(element) {
                self.manifestations
                    .entry(element.clone())
                    .or_default()
                    .insert(named(&row["manifestation"])?.clone());
            }
        }
        let mut rows = dataset.select(query::sightings(view)).await?;
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            if count == query::MAX_EDGES {
                self.leave_out("sightings of data elements", query::MAX_EDGES);
                break;
            }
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
            if count == query::MAX_FACTS {
                self.leave_out(
                    "statements about data elements",
                    query::MAX_FACTS,
                );
                break;
            }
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
            if value_bytes > MAX_VALUE_BYTES {
                self.left_out.insert(format!(
                    "a value of {} of {} is not shown among its evidence: it \
                     has {value_bytes} bytes, and {MAX_VALUE_BYTES} fit",
                    predicate.as_str(),
                    subject.as_str()
                ));
                continue;
            }
            bytes +=
                subject.as_str().len() + predicate.as_str().len() + value_bytes;
            if bytes > MAX_FACT_BYTES {
                self.leave_out(
                    "bytes of statements about data elements",
                    MAX_FACT_BYTES,
                );
                break;
            }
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
            "https://ekgf.org/ontology/data-element#manifestationValue";
        self.label_if_present(resource)
            .or_else(|| self.facts.get(resource)?.text(&[VALUE]))
            .unwrap_or_else(|| resource.as_str())
    }

    fn label_if_present(&self, resource: &NamedNode) -> Option<&str> {
        self.facts
            .get(resource)
            .and_then(|facts| facts.text(&LABELS))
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
        match self.values(DATA_ELEMENT_NS, property) {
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
