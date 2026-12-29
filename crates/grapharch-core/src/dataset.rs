//! Embedded or remote dataset with isolated contribution attempts and immutable
//! snapshots.

use {
    crate::namespace::term,
    anyhow::{Result, ensure},
    oxigraph::sparql::QueryResults,
    oxrdf::{
        BlankNode,
        GraphName,
        Literal,
        NamedNode,
        NamedNodeRef,
        Quad,
        Term,
    },
    sha2::{Digest, Sha256},
    std::{
        path::PathBuf,
        sync::{Arc, Mutex},
    },
    uuid::Uuid,
};

mod attempt;
mod backend;
mod lookup;
#[cfg(any(test, feature = "query-work"))]
mod query_work;
use backend::BackendStore;
pub use backend::SparqlStoreConfig;
mod reader;
mod reason_guard;
pub mod reasoning;
mod repeat_check;
mod settled;
mod snapshot;
pub use reader::Rows;
mod transfer;
pub use attempt::Attempt;

pub const CONTROL: &str = "urn:grapharch:control";
/// Maximum serialized data per contribution chunk.
pub const MAX_CHUNK_BYTES: usize = 1024 * 1024;
/// Maximum quads per contribution chunk.
pub const MAX_CHUNK_QUADS: usize = 256;

/// Lifecycle role of a contribution; plans never become source revision inputs.
#[derive(Clone, Copy, Debug)]
pub enum Stage {
    Collect,
    Reason,
    Document,
    Plan,
}
impl Stage {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Collect => "collect",
            Self::Reason => "reason",
            Self::Document => "document",
            Self::Plan => "plan",
        }
    }
}

/// A completed immutable contribution, independent of its current source head.
#[derive(Clone, Debug)]
pub struct CommittedContribution {
    pub(crate) owner:   NamedNode,
    pub(crate) version: NamedNode,
}

/// One shared dataset backend. All blocking storage operations leave Tokio
/// workers.
#[derive(Clone)]
pub struct Dataset {
    pub(crate) store: Arc<BackendStore>,
    coordination:     Arc<Mutex<()>>,
    reasoning:        reasoning::ReasonStage,
    point_reads:      lookup::PointReads,
    visibility:       lookup::Visibility,
    settled:          settled::Settled,
    network:          crate::network::Network,
    sources:          crate::source_lines::SourceRoots,
    /// SELECTs issued, for tests that bound a stage's query count.
    #[cfg(any(test, feature = "select-counter"))]
    pub select_calls: Arc<std::sync::atomic::AtomicUsize>,
    #[cfg(any(test, feature = "query-work"))]
    query_log:        query_work::QueryLog,
}

impl Dataset {
    /// Give the build that this dataset belongs to its network access. A
    /// dataset without one is offline.
    pub fn with_network(mut self, network: crate::network::Network) -> Self {
        self.network = network;
        self
    }

    /// The network access of the build that this dataset belongs to.
    pub fn network(&self) -> &crate::network::Network { &self.network }

    /// Where the files are that this dataset was collected from.
    pub(crate) fn sources(&self) -> &crate::source_lines::SourceRoots {
        &self.sources
    }

    /// Create an in-memory dataset.
    pub fn memory() -> Result<Self> {
        Ok(Self {
            #[cfg(any(test, feature = "query-work"))]
            query_log: query_work::QueryLog::default(),
            #[cfg(any(test, feature = "select-counter"))]
            select_calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            store: Arc::new(BackendStore::memory()?),
            coordination: Arc::new(Mutex::new(())),
            reasoning: reasoning::ReasonStage::default(),
            point_reads: lookup::PointReads::Memory,
            visibility: lookup::Visibility::default(),
            settled: settled::Settled::default(),
            network: crate::network::Network::offline(),
            sources: crate::source_lines::SourceRoots::default(),
        })
    }

    /// Open an exclusively owned persistent dataset without blocking the
    /// executor.
    pub async fn open(path: PathBuf) -> Result<Self> {
        Ok(Self {
            #[cfg(any(test, feature = "query-work"))]
            query_log: query_work::QueryLog::default(),
            #[cfg(any(test, feature = "select-counter"))]
            select_calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            coordination: Arc::new(Mutex::new(())),
            reasoning: reasoning::ReasonStage::default(),
            point_reads: lookup::PointReads::Disk,
            visibility: lookup::Visibility::default(),
            settled: settled::Settled::default(),
            network: crate::network::Network::offline(),
            sources: crate::source_lines::SourceRoots::default(),
            store: Arc::new(
                tokio::task::spawn_blocking(move || BackendStore::open(path))
                    .await??,
            ),
        })
    }

    /// Connect an external KG using the verified RDF4J transaction protocol.
    /// Generic query/update-only endpoints are intentionally not accepted as
    /// stores.
    pub async fn sparql(config: SparqlStoreConfig) -> Result<Self> {
        let remote = tokio::task::spawn_blocking(move || {
            backend::remote::RemoteStore::connect(config)
        })
        .await??;
        Ok(Self {
            store: Arc::new(BackendStore::Remote(remote)),
            coordination: Arc::new(Mutex::new(())),
            reasoning: reasoning::ReasonStage::default(),
            point_reads: lookup::PointReads::Query,
            visibility: lookup::Visibility::default(),
            settled: settled::Settled::default(),
            network: crate::network::Network::offline(),
            sources: crate::source_lines::SourceRoots::default(),
            #[cfg(any(test, feature = "query-work"))]
            query_log: query_work::QueryLog::default(),
            #[cfg(any(test, feature = "select-counter"))]
            select_calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        })
    }

    pub async fn run<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&BackendStore) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let dataset = self.clone();
        tokio::task::spawn_blocking(move || dataset.coordinated(operation))
            .await?
    }

    /// [`Self::run`] an operation that changes no contribution, so what was
    /// settled before it still holds.
    async fn observe<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&BackendStore) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let dataset = self.clone();
        tokio::task::spawn_blocking(move || dataset.exclusive(operation))
            .await?
    }

    pub(crate) fn coordinated<T>(
        &self,
        operation: impl FnOnce(&BackendStore) -> Result<T>,
    ) -> Result<T> {
        self.exclusive(|store| {
            let result = operation(store);
            self.settled.wrote();
            result
        })
    }

    fn exclusive<T>(
        &self,
        operation: impl FnOnce(&BackendStore) -> Result<T>,
    ) -> Result<T> {
        // Serialize embedded mutations and guarded promotion together;
        // repeatable reads alone do not provide a serializable predicate guard.
        let _guard = self
            .coordination
            .lock()
            .map_err(|_| anyhow::anyhow!("dataset coordinator was poisoned"))?;
        operation(&self.store)
    }

    /// Begin a source-owned attempt. A newer attempt supersedes an older one.
    pub async fn begin(
        &self,
        project: &str,
        collector: &str,
        source: &str,
        revision: &str,
    ) -> Result<Attempt> {
        self.begin_stage(
            project,
            collector,
            source,
            revision,
            Stage::Collect,
        )
        .await
    }

    /// Register a contribution with an explicit lifecycle role.
    pub async fn begin_stage(
        &self,
        project: &str,
        collector: &str,
        source: &str,
        revision: &str,
        stage: Stage,
    ) -> Result<Attempt> {
        let project = NamedNode::new(project)?;
        let collector = NamedNode::new(collector)?;
        ensure!(
            !revision.is_empty(),
            "source revision must not be empty"
        );
        let owner = identity("contribution", &[
            project.as_str(),
            collector.as_str(),
            source,
        ]);
        let version = identity("version", &[
            owner.as_str(),
            stage.name(),
            revision,
        ]);
        let attempt = NamedNode::new(format!(
            "urn:grapharch:attempt:{}",
            Uuid::new_v4()
        ))?;
        // bounded: the fixed description of one attempt.
        let stated = [
            (&owner, "pending", Term::from(attempt.clone())),
            (&attempt, "version", version.clone().into()),
            (&attempt, "collector", collector.into()),
            (&attempt, "project", project.into()),
            (
                &attempt,
                "stage",
                Literal::new_simple_literal(stage.name()).into(),
            ),
            (
                &attempt,
                "source",
                Literal::new_simple_literal(source).into(),
            ),
            (
                &attempt,
                "revision",
                Literal::new_simple_literal(revision).into(),
            ),
        ]
        .map(|(subject, property, value)| control(subject, property, value));
        let superseded = owner.clone();
        self.run(move |store| {
            store.transaction::<_, std::io::Error>(|mut transaction| {
                transaction.restate(
                    NamedNodeRef::new_unchecked(CONTROL),
                    &[
                        (superseded.as_ref(), term("pending").as_ref()),
                        (superseded.as_ref(), term("failed").as_ref()),
                    ],
                    &stated,
                )
            })?;
            Ok(())
        })
        .await?;
        Ok(Attempt {
            dataset: self.clone(),
            owner,
            version,
            id: attempt,
            stage,
            record: false,
        })
    }

    /// Remove one registered source contribution without deleting historical
    /// revisions.
    pub async fn remove(
        &self,
        project: &str,
        processor: &str,
        source: &str,
    ) -> Result<()> {
        let owner = identity("contribution", &[project, processor, source]);
        self.run(move |store| {
            let query = format!(
                "DELETE {{ GRAPH <{CONTROL}> {{ {owner} ?state ?value }} }} \
                 WHERE {{ GRAPH <{CONTROL}> {{ {owner} ?state ?value VALUES \
                 ?state {{ {} {} {} {} }} }} }}",
                term("head"),
                term("pending"),
                term("failed"),
                term("describesFile")
            );
            store.update(query.as_str())?;
            Ok(())
        })
        .await
    }

    /// Determine whether a source's current complete version already matches
    /// its dependencies.
    pub async fn is_current(
        &self,
        stage: Stage,
        project: &str,
        processor: &str,
        source: &str,
        revision: &str,
    ) -> Result<bool> {
        let owner = identity("contribution", &[project, processor, source]);
        let version = identity("version", &[
            owner.as_str(),
            stage.name(),
            revision,
        ]);
        self.observe(move |store| {
            if !store.contains(control(&owner, "head", version).as_ref())? {
                return Ok(false);
            }
            for unfinished in ["pending", "failed"] {
                if store
                    .quads_for_pattern(
                        Some(owner.as_ref().into()),
                        Some(term(unfinished).as_ref()),
                        None,
                        Some(NamedNodeRef::new_unchecked(CONTROL).into()),
                    )
                    .next()
                    .transpose()?
                    .is_some()
                {
                    return Ok(false);
                }
            }
            Ok(true)
        })
        .await
    }

    /// Reject assembly while the project's latest source attempts are
    /// incomplete or failed.
    pub async fn ensure_ready(&self, project: &str) -> Result<()> {
        let project = NamedNode::new(project)?;
        self.observe(move |store| {
            let query = format!(
                "SELECT ?source ?state WHERE {{ GRAPH <{CONTROL}> {{ ?owner \
                 ?state ?attempt . ?attempt {} {project} ; {} ?source . \
                 VALUES ?state {{ {} {} }} }} }} LIMIT 1",
                term("project"),
                term("source"),
                term("pending"),
                term("failed")
            );
            let QueryResults::Solutions(mut rows) =
                store.query(query.as_str())?
            else {
                anyhow::bail!("expected source readiness result")
            };
            if let Some(row) = rows.next().transpose()? {
                anyhow::bail!(
                    "project has an incomplete or failed input: {} ({})",
                    row["source"],
                    row["state"]
                );
            }
            Ok(())
        })
        .await
    }
}

pub fn identity(kind: &str, parts: &[&str]) -> NamedNode {
    let mut digest = Sha256::new();
    for part in parts {
        digest.update(part.len().to_be_bytes());
        digest.update(part.as_bytes());
    }
    NamedNode::new_unchecked(format!(
        "urn:grapharch:{kind}:{}",
        hex::encode(digest.finalize())
    ))
}

/// Whether [`identity`] made `node`, and no source names it.
pub fn is_identity(node: &NamedNode) -> bool {
    node.as_str()
        .strip_prefix("urn:grapharch:")
        .and_then(|rest| rest.rsplit_once(':'))
        .is_some_and(|(_, digest)| {
            digest.len() == 64 &&
                digest.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
}

/// One statement of the control graph.
fn control(
    subject: &NamedNode,
    property: &str,
    value: impl Into<Term>,
) -> Quad {
    Quad::new(
        subject.clone(),
        term(property),
        value,
        NamedNode::new_unchecked(CONTROL),
    )
}

pub(crate) fn original_graph(graph: &GraphName) -> Literal {
    // N-Quads graph spelling distinguishes default, named, and blank graphs
    // without reserving a user-visible IRI that could alias the default graph.
    Literal::new_simple_literal(graph.to_string())
}

/// The graph that [`original_graph`] spells as `spelled`.
pub fn stated_graph(spelled: &Literal) -> Result<GraphName> {
    let spelled = spelled.value();
    if spelled == GraphName::DefaultGraph.to_string() {
        return Ok(GraphName::DefaultGraph);
    }
    if let Some(blank) = spelled.strip_prefix("_:") {
        return Ok(BlankNode::new(blank)?.into());
    }
    let iri = spelled
        .strip_prefix('<')
        .and_then(|iri| iri.strip_suffix('>'))
        .ok_or_else(|| anyhow::anyhow!("{spelled} names no graph"))?;
    Ok(NamedNode::new(iri)?.into())
}

#[cfg(test)]
mod graph_spelling_tests {
    use super::*;

    #[test]
    fn every_graph_is_read_as_it_was_spelled() -> Result<()> {
        for graph in [
            GraphName::DefaultGraph,
            NamedNode::new("https://example.org/graph")?.into(),
            BlankNode::new("b1")?.into(),
        ] {
            assert_eq!(stated_graph(&original_graph(&graph))?, graph);
        }
        Ok(())
    }
}

#[cfg(test)]
mod logical_pattern_tests;

#[cfg(test)]
mod coordination_tests {
    use {
        super::*,
        std::{sync::Barrier, time::Duration},
    };

    #[tokio::test]
    async fn guarded_metadata_checks_and_source_writes_share_one_coordination_boundary()
    -> Result<()> {
        let dataset = Dataset::memory()?;
        let gate = Arc::new(Barrier::new(2));
        let held_gate = gate.clone();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let guarded_dataset = dataset.clone();
        let held = tokio::spawn(async move {
            guarded_dataset
                .run(move |_store| {
                    let _ = entered.send(());
                    held_gate.wait();
                    Ok(())
                })
                .await
        });
        ready.await?;
        let mut writer = tokio::spawn(async move {
            dataset
                .begin("urn:project", "urn:collector", "source", "r1")
                .await
        });
        let outcome =
            tokio::time::timeout(Duration::from_millis(30), &mut writer).await;
        let blocked = outcome.is_err();
        tokio::task::spawn_blocking(move || gate.wait()).await?;
        held.await??;
        if blocked {
            writer.await??;
        } else {
            outcome???;
        }
        ensure!(
            blocked,
            "a source write overtook the guarded metadata operation"
        );
        Ok(())
    }
}

#[cfg(test)]
mod identity_encoding_tests {
    #[test]
    fn dependency_upgrades_preserve_existing_content_addressed_identities() {
        assert_eq!(
            super::identity("test", &["abc", "def"]).as_str(),
            "urn:grapharch:test:\
             19e1bdaa45f95c790af886561eee00c622fdedb99c41248234702715ccd6d096"
        );
    }
}
