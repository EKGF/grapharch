use {
    super::{CONTROL, CommittedContribution, Dataset, Stage, identity},
    crate::namespace::term,
    anyhow::{Result, ensure},
    oxigraph::sparql::QueryResults,
    oxrdf::{NamedNode, Quad},
    sha2::{Digest, Sha256},
    uuid::Uuid,
};

impl Dataset {
    /// Pin all current contribution heads in one atomic SPARQL update.
    /// Snapshots contain only metadata pointers; source assertions are not
    /// copied.
    pub async fn snapshot(&self) -> Result<NamedNode> {
        // Nothing that is read for a publication may take what follows for
        // what a source states.
        self.snapshot_matching(format!(
            "FILTER NOT EXISTS {{ ?version {} ?attempt . ?attempt {} \
             \"infer\" }}",
            term("data"),
            term("stage")
        ))
        .await
    }

    /// Pin only this project's collected/documented contributions, excluding
    /// plans.
    /// The mandatory Reason stage first brings the project's inference up to
    /// date with its collected input.
    pub async fn snapshot_for(&self, project: &str) -> Result<NamedNode> {
        // Boxed: callers' futures must not hold the whole Reason stage.
        Box::pin(self.ensure_reasoned(project)).await?;
        let project = NamedNode::new(project)?;
        let filter = format!(
            "?version {} ?attempt . ?attempt {} {project} ; {} ?stage . \
             VALUES ?stage {{ \"collect\" \"reason\" \"document\" }}",
            term("data"),
            term("project"),
            term("stage")
        );
        self.snapshot_matching(filter).await
    }

    /// Pin source assertions and shipped engine definitions without feeding
    /// generated documentation back into a documentor's input revision.
    pub async fn snapshot_collected_for(
        &self,
        project: &str,
    ) -> Result<NamedNode> {
        // Definition metadata must be part of the first documentor input,
        // not appear only after assembly and change the next identical build.
        crate::catalogue::retain(self, project).await?;
        self.snapshot_collected_only(project).await
    }

    /// Pin source assertions as they are, without retaining engine
    /// definitions first.
    pub(super) async fn snapshot_collected_only(
        &self,
        project: &str,
    ) -> Result<NamedNode> {
        let project = NamedNode::new(project)?;
        self.snapshot_matching(format!(
            "?version {} ?attempt . ?attempt {} {project} ; {} \"collect\"",
            term("data"),
            term("project"),
            term("stage")
        ))
        .await
    }

    /// Pin current collected and inferred facts, excluding generated
    /// documentation.
    pub async fn snapshot_document_input_for(
        &self,
        project: &str,
    ) -> Result<NamedNode> {
        crate::catalogue::retain(self, project).await?;
        // Boxed: callers' futures must not hold the whole Reason stage.
        Box::pin(self.ensure_reasoned(project)).await?;
        let project = NamedNode::new(project)?;
        self.snapshot_matching(format!(
            "?version {} ?attempt . ?attempt {} {project} ; {} ?stage . \
             VALUES ?stage {{ \"collect\" \"reason\" }}",
            term("data"),
            term("project"),
            term("stage"),
        ))
        .await
    }

    /// Pin collected assertions owned by one source processor, so discovering
    /// ontology declarations cannot accidentally select another source.
    pub async fn snapshot_for_processor(
        &self,
        project: &str,
        processor: &str,
    ) -> Result<NamedNode> {
        self.snapshot_of(project, processor, Stage::Collect).await
    }

    /// Pin what one planner recorded, which no other snapshot includes.
    pub(crate) async fn snapshot_planned_by(
        &self,
        project: &str,
        planner: &str,
    ) -> Result<NamedNode> {
        self.snapshot_of(project, planner, Stage::Plan).await
    }

    /// Pin the contributions of one processor in one stage.
    async fn snapshot_of(
        &self,
        project: &str,
        processor: &str,
        stage: Stage,
    ) -> Result<NamedNode> {
        let project = NamedNode::new(project)?;
        let processor = NamedNode::new(processor)?;
        let stage = stage.name();
        self.snapshot_matching(format!(
            "?version {} ?attempt . ?attempt {} {project} ; {} {processor} ; \
             {} \"{stage}\"",
            term("data"),
            term("project"),
            term("collector"),
            term("stage")
        ))
        .await
    }

    async fn snapshot_matching(&self, filter: String) -> Result<NamedNode> {
        let dataset = self.clone();
        // The capture and the snapshot name contributions; they change none.
        self.observe(move |store| {
            if let Some(snapshot) = dataset.settled.snapshot(&filter) {
                return Ok(snapshot);
            }
            // A staging snapshot is captured by one transactional update.
            let capture = NamedNode::new(format!(
                "urn:grapharch:capture:{}",
                Uuid::new_v4()
            ))?;
            store.update(
                format!(
                    "INSERT {{ GRAPH {capture} {{ ?owner {} ?version }} }} \
                     WHERE {{ GRAPH <{CONTROL}> {{ ?owner {} ?version . \
                     {filter} }} }}",
                    term("head"),
                    term("head")
                )
                .as_str(),
            )?;
            if let Err(error) =
                super::reason_guard::check_capture(store, &capture)
            {
                store.update(&format!("DROP SILENT GRAPH {capture}"))?;
                return Err(error);
            }
            let mut digest = Sha256::new();
            if let QueryResults::Solutions(rows) = store.query(
                format!(
                    "SELECT ?owner ?version WHERE {{ GRAPH {capture} {{ \
                     ?owner {} ?version }} }} ORDER BY ?owner ?version",
                    term("head")
                )
                .as_str(),
            )? {
                for row in rows {
                    let row = row?;
                    digest.update(format!(
                        "{} {}\n",
                        row["owner"], row["version"]
                    ));
                }
            }
            let revision = NamedNode::new(format!(
                "urn:grapharch:snapshot:{}",
                hex::encode(digest.finalize())
            ))?;
            store.update(
                format!(
                    "INSERT {{ GRAPH {revision} {{ ?s ?p ?o }} }} WHERE {{ \
                     GRAPH {capture} {{ ?s ?p ?o }} }}; DROP SILENT GRAPH \
                     {capture}"
                )
                .as_str(),
            )?;
            dataset.settled.pinned(filter, revision.clone());
            Ok(revision)
        })
        .await
    }

    /// Pin an acknowledged contribution directly, even after its head is
    /// superseded.
    pub async fn pin(
        &self,
        receipt: &CommittedContribution,
    ) -> Result<NamedNode> {
        let receipt = receipt.clone();
        self.run(move |store| {
            ensure!(
                store
                    .quads_for_pattern(
                        Some(receipt.version.as_ref().into()),
                        Some(term("data").as_ref()),
                        None,
                        Some(NamedNode::new_unchecked(CONTROL).as_ref().into())
                    )
                    .next()
                    .transpose()?
                    .is_some(),
                "contribution has not committed"
            );
            let snapshot = identity("pinned-contribution", &[
                receipt.owner.as_str(),
                receipt.version.as_str(),
            ]);
            store.insert(
                Quad::new(
                    receipt.owner,
                    term("head"),
                    receipt.version,
                    snapshot.clone(),
                )
                .as_ref(),
            )?;
            Ok(snapshot)
        })
        .await
    }
}
