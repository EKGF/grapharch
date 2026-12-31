use {
    super::{
        CONTROL,
        Dataset,
        MAX_CHUNK_BYTES,
        MAX_CHUNK_QUADS,
        backend::Transaction,
        control,
        identity,
        original_graph,
    },
    crate::{
        file_identity::IdentifiedFile,
        namespace::{RDF_TYPE, term},
    },
    anyhow::{Result, ensure},
    oxigraph::sparql::QueryResults,
    oxrdf::{GraphName, Literal, NamedNode, NamedNodeRef, Quad, QuadRef},
    std::io,
};

/// One isolated, source-owned streaming contribution attempt.
/// Dropping it never promotes incomplete assertions.
#[derive(Clone)]
pub struct Attempt {
    pub(super) dataset: Dataset,
    pub(super) owner:   NamedNode,
    pub(super) version: NamedNode,
    pub(super) id:      NamedNode,
    pub(super) stage:   super::Stage,
    /// Whether the assertions also record the run that made them.
    pub(super) record:  bool,
}

impl Attempt {
    pub(crate) fn receipt(&self) -> super::CommittedContribution {
        super::CommittedContribution {
            owner:   self.owner.clone(),
            version: self.version.clone(),
        }
    }

    /// The assertions also record the run that made them, so another run at
    /// the same revision may assert something else. The first record stands.
    pub(crate) fn records_run(&mut self) { self.record = true; }

    /// Stable source contribution identity.
    pub fn owner(&self) -> &NamedNode { &self.owner }

    /// What `quad` counts for in a chunk.
    pub(crate) fn staged_bytes(quad: &Quad) -> usize {
        quad.to_string().len() + 256
    }

    /// Write a bounded chunk to private staging graphs.
    pub async fn push(&self, quads: Vec<Quad>) -> Result<()> {
        ensure!(
            quads.len() <= MAX_CHUNK_QUADS,
            "chunk exceeds quad limit"
        );
        let mut bytes = 0usize;
        for quad in &quads {
            bytes = bytes
                .checked_add(Self::staged_bytes(quad))
                .ok_or_else(|| anyhow::anyhow!("chunk size overflow"))?;
            ensure!(
                bytes <= MAX_CHUNK_BYTES,
                "chunk exceeds byte limit"
            );
        }
        let attempt = self.clone();
        self.dataset
            .run(move |store| {
                store.transaction::<_, io::Error>(|mut transaction| {
                    attempt.check_pending(&transaction)?;
                    // The staging graph of the previous quad, usually this
                    // one's too.
                    let mut staged: Option<(&GraphName, NamedNode)> = None;
                    for quad in &quads {
                        let physical = match staged.take() {
                            Some((graph, physical))
                                if graph == &quad.graph_name =>
                            {
                                physical
                            },
                            _ => {
                                attempt.stage_graph(
                                    &mut transaction,
                                    &quad.graph_name,
                                )?
                            },
                        };
                        transaction.insert(QuadRef::new(
                            quad.subject.as_ref(),
                            quad.predicate.as_ref(),
                            quad.object.as_ref(),
                            physical.as_ref(),
                        ))?;
                        staged = Some((&quad.graph_name, physical));
                    }
                    Ok(())
                })?;
                Ok(())
            })
            .await
    }

    /// Record the private graph that stages this attempt's part of the
    /// original graph `original`.
    fn stage_graph(
        &self,
        transaction: &mut Transaction<'_, '_>,
        original: &GraphName,
    ) -> io::Result<NamedNode> {
        let original = original_graph(original);
        let physical = identity("graph", &[self.id.as_str(), original.value()]);
        transaction
            .insert(control(&physical, "attempt", self.id.clone()).as_ref())?;
        transaction
            .insert(control(&physical, "original", original).as_ref())?;
        Ok(physical)
    }

    /// Link the contribution to the file it is made from, if it is made from
    /// one, and record whether it states RDF. This is about the contribution,
    /// so it is no part of what the contribution states and does not depend on
    /// the revision of the file.
    pub(crate) async fn describe(
        &self,
        file: Option<IdentifiedFile>,
        states_rdf: bool,
    ) -> Result<()> {
        // bounded: the link, the type and path of one file, and the mark.
        let stated: Vec<Quad> = file
            .into_iter()
            .flat_map(|file| {
                let iri = NamedNode::from(file.iri);
                [
                    control(&self.owner, "describesFile", iri.clone()),
                    Quad::new(
                        iri.clone(),
                        NamedNode::new_unchecked(RDF_TYPE),
                        term("SourceFile"),
                        NamedNode::new_unchecked(CONTROL),
                    ),
                    control(
                        &iri,
                        "filePath",
                        Literal::new_simple_literal(file.path),
                    ),
                ]
            })
            .chain(states_rdf.then(|| {
                control(&self.owner, "statesRdf", Literal::from(true))
            }))
            .collect();
        let attempt = self.clone();
        self.dataset
            .run(move |store| {
                store.transaction::<_, io::Error>(|mut transaction| {
                    attempt.check_pending(&transaction)?;
                    transaction.restate(
                        NamedNodeRef::new_unchecked(CONTROL),
                        &[
                            (
                                attempt.owner.as_ref(),
                                term("describesFile").as_ref(),
                            ),
                            (
                                attempt.owner.as_ref(),
                                term("statesRdf").as_ref(),
                            ),
                        ],
                        &stated,
                    )
                })?;
                Ok(())
            })
            .await
    }

    fn check_pending(
        &self,
        transaction: &Transaction<'_, '_>,
    ) -> io::Result<()> {
        if !transaction.contains(
            Quad::new(
                self.owner.clone(),
                term("pending"),
                self.id.clone(),
                NamedNode::new_unchecked(CONTROL),
            )
            .as_ref(),
        )? {
            return Err(io::Error::other(
                "contribution attempt was superseded or already completed",
            ));
        }
        Ok(())
    }

    pub(crate) async fn with_revision(
        mut self,
        revision: &str,
    ) -> Result<Self> {
        ensure!(
            !revision.is_empty(),
            "source revision must not be empty"
        );
        let next_version = identity("version", &[
            self.owner.as_str(),
            self.stage.name(),
            revision,
        ]);
        let attempt = self.clone();
        let revision = revision.to_owned();
        let version = next_version.clone();
        self.dataset
            .run(move |store| {
                store.transaction::<_, io::Error>(|mut transaction| {
                    attempt.check_pending(&transaction)?;
                    transaction.restate(
                        NamedNodeRef::new_unchecked(CONTROL),
                        &[
                            (attempt.id.as_ref(), term("version").as_ref()),
                            (attempt.id.as_ref(), term("revision").as_ref()),
                        ],
                        &[
                            control(&attempt.id, "version", version.clone()),
                            control(
                                &attempt.id,
                                "revision",
                                Literal::new_simple_literal(&revision),
                            ),
                        ],
                    )?;
                    Ok(())
                })?;
                Ok(())
            })
            .await?;
        self.version = next_version;
        Ok(self)
    }

    /// Atomically publish a complete contribution; unchanged versions are
    /// reused.
    pub async fn complete(self) -> Result<()> {
        self.complete_cancellable(tokio_util::sync::CancellationToken::new())
            .await
    }

    pub(super) async fn complete_cancellable(
        self,
        cancellation: tokio_util::sync::CancellationToken,
    ) -> Result<()> {
        let attempt = self.clone();
        self.dataset
            .run(move |store| {
                store.transaction::<_, io::Error>(|mut transaction| {
                    attempt.check_pending(&transaction)?;
                    super::reason_guard::check_pending_input(
                        &transaction,
                        &attempt,
                    )?;
                    if cancellation.is_cancelled() {
                        return Err(io::Error::other(
                            "contribution cancelled before promotion",
                        ));
                    }
                    // A cold version has no old quad set to compare. A warm
                    // one is compared graph by graph with indexed lookups:
                    // a SPARQL set difference rescans every staged graph
                    // per triple, quadratic in the contribution.
                    let previous = attempt.previous_data(&transaction)?;
                    if let Some(previous) = &previous &&
                        !attempt.record &&
                        attempt.differs_from(&transaction, previous)?
                    {
                        return Err(io::Error::other(
                            "same input revision produced different \
                             contribution content",
                        ));
                    }
                    // bounded: the new head and the version's first data.
                    let mut stated = vec![control(
                        &attempt.owner,
                        "head",
                        attempt.version.clone(),
                    )];
                    if previous.is_none() {
                        stated.push(control(
                            &attempt.version,
                            "data",
                            attempt.id.clone(),
                        ));
                    }
                    transaction.restate(
                        NamedNodeRef::new_unchecked(CONTROL),
                        &[
                            (attempt.owner.as_ref(), term("head").as_ref()),
                            (attempt.owner.as_ref(), term("pending").as_ref()),
                        ],
                        &stated,
                    )?;
                    if previous.is_some() {
                        discard_unreferenced(&mut transaction, &attempt.id)?;
                    }
                    Ok(())
                })?;
                Ok(())
            })
            .await
    }

    fn previous_data(
        &self,
        transaction: &Transaction<'_, '_>,
    ) -> io::Result<Option<NamedNode>> {
        let mut rows = transaction.quads_for_pattern(
            Some(self.version.as_ref().into()),
            Some(term("data").as_ref()),
            None,
            Some(NamedNode::new_unchecked(CONTROL).as_ref().into()),
        );
        let previous = rows.next().transpose()?.map(|quad| quad.object);
        if rows.next().transpose()?.is_some() {
            return Err(io::Error::other(
                "version has conflicting data pointers",
            ));
        }
        match previous {
            None => Ok(None),
            Some(oxrdf::Term::NamedNode(previous)) => Ok(Some(previous)),
            Some(_) => {
                Err(io::Error::other(
                    "version data pointer must be an IRI",
                ))
            },
        }
    }

    // Both attempts are constants so the immutable-version comparison cannot
    // choose a join over every version or every physical graph in the store.
    /// Abort without replacing the active contribution, retaining failure
    /// diagnostics.
    pub async fn abort(self) -> Result<()> {
        let attempt = self.clone();
        self.dataset
            .run(move |store| {
                let update = format!(
                    "DELETE {{ GRAPH <{CONTROL}> {{ {} {} {} }} }} INSERT {{ \
                     GRAPH <{CONTROL}> {{ {} {} {} }} }} WHERE {{ GRAPH \
                     <{CONTROL}> {{ {} {} {} }} }}",
                    attempt.owner,
                    term("pending"),
                    attempt.id,
                    attempt.owner,
                    term("failed"),
                    attempt.id,
                    attempt.owner,
                    term("pending"),
                    attempt.id
                );
                store.transaction::<_, io::Error>(|mut transaction| {
                    transaction.update(update.as_str())?;
                    discard_unreferenced(&mut transaction, &attempt.id)?;
                    Ok(())
                })?;
                Ok(())
            })
            .await
    }
}

fn discard_unreferenced(
    transaction: &mut Transaction<'_, '_>,
    attempt: &NamedNode,
) -> io::Result<()> {
    // Only existence is needed here. Decoding a freshly inserted ga:data
    // quad before commit asks Oxigraph's disk dictionary for uncommitted
    // strings. ASK stays in the encoded transaction view and also avoids
    // materializing a quad for this guard.
    if let QueryResults::Boolean(true) = transaction.query(&format!(
        "ASK {{ GRAPH <{CONTROL}> {{ ?version {} {attempt} }} }}",
        term("data"),
    ))? {
        return Ok(());
    }
    let mappings = transaction
        .quads_for_pattern(
            None,
            Some(term("attempt").as_ref()),
            Some(attempt.as_ref().into()),
            Some(NamedNode::new_unchecked(CONTROL).as_ref().into()),
        )
        .take(100_001)
        .collect::<io::Result<Vec<_>>>()?;
    ensure_metadata_budget(mappings.len())?;
    for mapping in mappings {
        let oxrdf::NamedOrBlankNode::NamedNode(graph) = mapping.subject else {
            return Err(io::Error::other("invalid physical graph mapping"));
        };
        transaction.remove_named_graph(graph.as_ref())?;
        let metadata = transaction
            .quads_for_pattern(
                Some(graph.as_ref().into()),
                None,
                None,
                Some(NamedNode::new_unchecked(CONTROL).as_ref().into()),
            )
            .take(100_001)
            .collect::<io::Result<Vec<_>>>()?;
        ensure_metadata_budget(metadata.len())?;
        for metadata in metadata {
            transaction.remove(metadata.as_ref())?;
        }
    }
    Ok(())
}

fn ensure_metadata_budget(size: usize) -> io::Result<()> {
    if size > 100_000 {
        Err(io::Error::other(
            "attempt cleanup exceeds 100000 metadata-row budget",
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "attempt_tests.rs"]
mod tests;
