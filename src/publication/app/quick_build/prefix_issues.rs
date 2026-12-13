//! Record the namespace prefix conflicts of a website's RDF sources as
//! quality issues, retained with the documented revision.
use {
    crate::publication::{
        core::{
            dataset::Stage,
            diagnostic_graph::Observer,
            writer::GraphWriter,
        },
        documentors::support::source_prefixes::PrefixConflicts,
    },
    anyhow::Result,
    oxrdf::NamedNode,
};

const PROCESSOR: &str = "urn:grapharch:namespace-prefixes";

/// Write one issue per conflicting prefix; nothing when there is none.
pub(super) async fn record(
    writer: &GraphWriter,
    project: &NamedNode,
    snapshot: &NamedNode,
    conflicts: &PrefixConflicts,
) -> Result<()> {
    let issues = conflicts.issues();
    if issues.is_empty() {
        return Ok(())
    }
    let mut stream = writer
        .begin_stage(
            project.as_str(),
            PROCESSOR,
            "namespace-prefixes",
            snapshot.as_str(),
            Stage::Document,
        )
        .await?;
    let observer = Observer {
        project:   project.as_str(),
        processor: PROCESSOR,
        source:    "namespace-prefixes",
    };
    let result = async {
        for issue in issues {
            observer.contribute(&mut stream, project, issue).await?;
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;
    if let Err(error) = result {
        stream.abort().await?;
        return Err(error);
    }
    stream.complete().await
}
