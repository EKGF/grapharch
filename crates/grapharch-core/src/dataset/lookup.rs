//! Point reads of a pinned snapshot: the values of one property of one
//! subject, and whether a statement is present.
//!
//! A build asks hundreds of thousands of these. An embedded store answers
//! them from its indexes; parsing and planning a SPARQL query for each took
//! most of the time of a build. Both ways see exactly the statements
//! [`Dataset::logical_pattern`] matches.
use {
    super::{CONTROL, Dataset, Rows, backend::BackendStore},
    crate::namespace::term,
    anyhow::Result,
    oxigraph::sparql::{QuerySolution, Variable},
    oxrdf::{
        GraphName,
        NamedNode,
        NamedNodeRef,
        NamedOrBlankNode,
        Quad,
        Term,
        TermRef,
    },
    std::{
        collections::HashMap,
        io,
        sync::{Arc, Mutex, PoisonError},
    },
};

/// Most values one point read holds; a property with more is streamed.
const MAX_VALUES: usize = 64;

/// How a dataset answers point reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PointReads {
    /// Memory indexes, read where they are asked for.
    Memory,
    /// Disk indexes, read off the async workers.
    Disk,
    /// One SPARQL query each, at a remote store.
    Query,
}

/// Which physical graphs each pinned snapshot shows. Snapshots, versions and
/// completed attempts never change, so neither does an answer.
#[derive(Clone, Default)]
pub(super) struct Visibility(
    // bounded: one flag per snapshot and contribution graph a read met.
    Arc<Mutex<HashMap<NamedNode, HashMap<NamedNode, bool>>>>,
);

impl Visibility {
    /// Forget every answer, after the store's content was replaced.
    pub(super) fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Whether `snapshot` shows the statements of `physical`.
    fn shows(
        &self,
        store: &BackendStore,
        snapshot: &NamedNode,
        physical: &NamedNode,
    ) -> io::Result<bool> {
        if let Some(known) = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(snapshot)
            .and_then(|graphs| graphs.get(physical))
        {
            return Ok(*known);
        }
        let shown = Self::read(store, snapshot, physical)?;
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(snapshot.clone())
            .or_default()
            .insert(physical.clone(), shown);
        Ok(shown)
    }

    /// Follow a physical graph to its attempt, the versions whose data that
    /// is, and an owner whose head in `snapshot` is one of them.
    fn read(
        store: &BackendStore,
        snapshot: &NamedNode,
        physical: &NamedNode,
    ) -> io::Result<bool> {
        let control = NamedNodeRef::new_unchecked(CONTROL);
        for attempt in store.quads_for_pattern(
            Some(physical.as_ref().into()),
            Some(term("attempt").as_ref()),
            None,
            Some(control.into()),
        ) {
            for version in store.quads_for_pattern(
                None,
                Some(term("data").as_ref()),
                Some(attempt?.object.as_ref()),
                Some(control.into()),
            ) {
                let version = match version?.subject {
                    NamedOrBlankNode::NamedNode(version) => version,
                    NamedOrBlankNode::BlankNode(_) => continue,
                };
                if store
                    .quads_for_pattern(
                        None,
                        Some(term("head").as_ref()),
                        Some(version.as_ref().into()),
                        Some(snapshot.as_ref().into()),
                    )
                    .next()
                    .transpose()?
                    .is_some()
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

impl Dataset {
    /// Whether only this process writes the store, so that nothing changes
    /// it unnoticed.
    pub(super) fn is_exclusive(&self) -> bool {
        self.point_reads != PointReads::Query
    }

    /// The distinct values of `predicate` on `subject` in `snapshot`, as
    /// rows binding `?value`.
    pub(crate) async fn values(
        &self,
        snapshot: &NamedNode,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Rows> {
        let read = {
            let (snapshot, subject, predicate) = (
                snapshot.clone(),
                subject.clone(),
                predicate.clone(),
            );
            self.point_read(move |store, visibility| {
                values(store, visibility, &snapshot, &subject, &predicate)
            })
            .await?
        };
        if let Some(Some(values)) = read {
            self.count_read();
            let variables: Arc<[Variable]> =
                Arc::from([Variable::new_unchecked("value")]);
            return Ok(Rows::ready(
                values
                    .into_iter()
                    .map(|value| {
                        QuerySolution::from((variables.clone(), vec![Some(
                            value,
                        )]))
                    })
                    .collect(), // bounded: MAX_VALUES.
            ));
        }
        let pattern = Self::logical_pattern(
            snapshot,
            &format!("{subject} {predicate} ?value"),
            0,
        );
        self.select(format!(
            "SELECT DISTINCT ?value WHERE {{ {pattern} }}"
        ))
        .await
    }

    /// The distinct values of each of `predicates` on `subject` in
    /// `snapshot`, as rows binding `?predicate` and `?value`.
    pub(crate) async fn properties(
        &self,
        snapshot: &NamedNode,
        subject: &NamedNode,
        predicates: Vec<NamedNode>, // bounded: named by the caller.
    ) -> Result<Rows> {
        let read = {
            let (snapshot, subject, predicates) = (
                snapshot.clone(),
                subject.clone(),
                predicates.clone(),
            );
            self.point_read(move |store, visibility| {
                let mut rows = Vec::new(); // bounded: MAX_VALUES for each predicate.
                for predicate in predicates {
                    let Some(values) = values(
                        store, visibility, &snapshot, &subject, &predicate,
                    )?
                    else {
                        return Ok(None);
                    };
                    rows.extend(values.into_iter().map(|value| {
                        vec![Some(predicate.clone().into()), Some(value)]
                    }));
                }
                Ok(Some(rows))
            })
            .await?
        };
        if let Some(Some(rows)) = read {
            self.count_read();
            let variables: Arc<[Variable]> = Arc::from([
                Variable::new_unchecked("predicate"),
                Variable::new_unchecked("value"),
            ]);
            return Ok(Rows::ready(
                rows.into_iter()
                    .map(|row| QuerySolution::from((variables.clone(), row)))
                    .collect(), // bounded: as read above.
            ));
        }
        let pattern = Self::logical_pattern(
            snapshot,
            &format!("{subject} ?predicate ?value"),
            0,
        );
        let predicates = predicates
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        self.select(format!(
            "SELECT DISTINCT ?predicate ?value WHERE {{ VALUES ?predicate {{ \
             {predicates} }} {pattern} }}"
        ))
        .await
    }

    /// Whether `snapshot` states `predicate` with `object`, about `subject`
    /// when one is given.
    pub(crate) async fn states(
        &self,
        snapshot: &NamedNode,
        subject: Option<&NamedNode>,
        predicate: NamedNodeRef<'_>,
        object: &NamedNode,
    ) -> Result<bool> {
        let read = {
            let (snapshot, subject, predicate, object) = (
                snapshot.clone(),
                subject.cloned(),
                predicate.into_owned(),
                object.clone(),
            );
            self.point_read(move |store, visibility| {
                states(
                    store,
                    visibility,
                    &snapshot,
                    subject.as_ref(),
                    &predicate,
                    object.as_ref().into(),
                )
            })
            .await?
        };
        if let Some(found) = read {
            self.count_read();
            return Ok(found);
        }
        let subject =
            subject.map_or_else(|| "?subject".to_owned(), ToString::to_string);
        let pattern = Self::logical_pattern(
            snapshot,
            &format!("{subject} {predicate} {object}"),
            0,
        );
        let mut rows = self
            .select(format!(
                "SELECT ?_physical0 WHERE {{ {pattern} }} LIMIT 1"
            ))
            .await?;
        Ok(rows.next().await?.is_some())
    }

    /// This dataset, with every point read answered as at a remote store.
    #[cfg(test)]
    pub(super) fn answering_by_query(&self) -> Self {
        Self { point_reads: PointReads::Query, ..self.clone() }
    }

    /// Whether `subject` has a value of `predicate` in the physical `graph`.
    pub(super) async fn states_any(
        &self,
        graph: &NamedNode,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<bool> {
        let read = {
            let (graph, subject, predicate) =
                (graph.clone(), subject.clone(), predicate.clone());
            self.point_read(move |store, _| {
                Ok(store
                    .quads_for_pattern(
                        Some(subject.as_ref().into()),
                        Some(predicate.as_ref()),
                        None,
                        Some(graph.as_ref().into()),
                    )
                    .next()
                    .transpose()?
                    .is_some())
            })
            .await?
        };
        if let Some(found) = read {
            return Ok(found);
        }
        let mut rows = self
            .select(format!(
                "SELECT ?value WHERE {{ GRAPH {graph} {{ {subject} \
                 {predicate} ?value }} }} LIMIT 1"
            ))
            .await?;
        Ok(rows.next().await?.is_some())
    }

    /// Whether `snapshot` shows a statement that `matches`, found in one pass
    /// over the store; `None` when only SPARQL reaches the store.
    pub(crate) async fn shows_any(
        &self,
        snapshot: &NamedNode,
        matches: impl Fn(&Quad) -> bool + Send + 'static,
    ) -> Result<Option<bool>> {
        if self.point_reads == PointReads::Query {
            return Ok(None);
        }
        let (snapshot, visibility) =
            (snapshot.clone(), self.visibility.clone());
        self.observe(move |store| {
            for quad in store.quads_for_pattern(None, None, None, None) {
                let quad = quad?;
                if let GraphName::NamedNode(physical) = &quad.graph_name &&
                    matches(&quad) &&
                    visibility.shows(store, &snapshot, physical)?
                {
                    return Ok(Some(true));
                }
            }
            Ok(Some(false))
        })
        .await
    }

    /// Run `read` on the embedded indexes; `None` when only SPARQL reaches
    /// the store.
    pub(super) async fn point_read<T: Send + 'static>(
        &self,
        read: impl FnOnce(&BackendStore, &Visibility) -> io::Result<T>
        + Send
        + 'static,
    ) -> Result<Option<T>> {
        match self.point_reads {
            PointReads::Memory => {
                // Let other tasks run between thousands of ready answers.
                tokio::task::consume_budget().await;
                Ok(Some(read(&self.store, &self.visibility)?))
            },
            PointReads::Disk => {
                let (store, visibility) =
                    (self.store.clone(), self.visibility.clone());
                Ok(Some(
                    tokio::task::spawn_blocking(move || {
                        read(&store, &visibility)
                    })
                    .await??,
                ))
            },
            PointReads::Query => Ok(None),
        }
    }

    /// A point read counts as a SELECT for tests that bound a stage's reads.
    fn count_read(&self) {
        #[cfg(any(test, feature = "select-counter"))]
        self.select_calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The distinct visible values, or `None` when there are too many to hold.
fn values(
    store: &BackendStore,
    visibility: &Visibility,
    snapshot: &NamedNode,
    subject: &NamedNode,
    predicate: &NamedNode,
) -> io::Result<Option<Vec<Term>>> {
    let mut values = Vec::new(); // bounded: MAX_VALUES.
    for quad in store.quads_for_pattern(
        Some(subject.as_ref().into()),
        Some(predicate.as_ref()),
        None,
        None,
    ) {
        let quad = quad?;
        let GraphName::NamedNode(physical) = &quad.graph_name else {
            continue
        };
        if values.contains(&quad.object) ||
            !visibility.shows(store, snapshot, physical)?
        {
            continue;
        }
        if values.len() == MAX_VALUES {
            return Ok(None);
        }
        values.push(quad.object);
    }
    Ok(Some(values))
}

fn states(
    store: &BackendStore,
    visibility: &Visibility,
    snapshot: &NamedNode,
    subject: Option<&NamedNode>,
    predicate: &NamedNode,
    object: TermRef<'_>,
) -> io::Result<bool> {
    for quad in store.quads_for_pattern(
        subject.map(|subject| subject.as_ref().into()),
        Some(predicate.as_ref()),
        Some(object),
        None,
    ) {
        if let GraphName::NamedNode(physical) = &quad?.graph_name &&
            visibility.shows(store, snapshot, physical)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
#[path = "lookup_tests.rs"]
mod tests;
