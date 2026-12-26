//! The `ga:CollectorUse` instances a project configures.
use {
    crate::{
        collector_kind::CollectorKind,
        limits::COLLECTOR_USES,
        view::RevisionView,
    },
    anyhow::{Context, Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

/// One configured collector of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectorUse {
    /// The configured use, which owns what its collectors contribute.
    pub processor: NamedNode,
    /// The collector definition it selects.
    pub kind:      CollectorKind,
}

impl CollectorUse {
    /// The collectors `project` configures in `definitions`, in the order of
    /// their IRIs. The budget is checked before any use is read.
    pub async fn configured(
        definitions: &RevisionView,
        project: &NamedNode,
    ) -> Result<Vec<Self>> {
        let mut rows = definitions.objects(project, "collector").await?;
        let mut processors = Vec::new(); // bounded: COLLECTOR_USES.
        while let Some(row) = rows.next().await? {
            ensure!(
                processors.len() < COLLECTOR_USES,
                "{project} exceeds the {COLLECTOR_USES}-collector budget"
            );
            let Term::NamedNode(processor) = &row["value"] else {
                bail!("{project} ga:collector must identify an IRI")
            };
            processors.push(processor.clone());
        }
        processors.sort();
        let mut uses = Vec::with_capacity(processors.len());
        for processor in processors {
            uses.push(Self::read(definitions, processor).await?);
        }
        Ok(uses)
    }

    async fn read(
        definitions: &RevisionView,
        processor: NamedNode,
    ) -> Result<Self> {
        let kind = async {
            ensure!(
                definitions.has_type(&processor, "CollectorUse").await?,
                "collector must be typed ga:CollectorUse"
            );
            CollectorKind::from_node(
                &definitions.node(&processor, "collectorType").await?,
            )
        }
        .await
        .with_context(|| format!("configured collector use {processor}"))?;
        Ok(Self { processor, kind })
    }
}
