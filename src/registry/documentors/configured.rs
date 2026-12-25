//! The `ga:DocumentorUse` instances a project configures.
use {
    anyhow::{Result, bail, ensure},
    grapharch_core::{documentor_kind::DocumentorKind, view::RevisionView},
    oxrdf::{NamedNode, Term},
};

/// One configured documentor of a project.
pub struct DocumentorUse {
    /// The configured use, which owns what its documentor writes.
    pub processor: NamedNode,
    /// The documentor definition it selects.
    pub kind:      DocumentorKind,
}

impl DocumentorUse {
    /// Most documentors one project configures.
    const MAX_USES: usize = 8;

    /// The documentors `project` configures in `definitions`, in the order
    /// of their IRIs.
    pub async fn configured(
        definitions: &RevisionView,
        project: &NamedNode,
    ) -> Result<Vec<Self>> {
        let mut rows = definitions.objects(project, "documentor").await?;
        let mut processors = Vec::new(); // bounded: MAX_USES.
        while let Some(row) = rows.next().await? {
            ensure!(
                processors.len() < Self::MAX_USES,
                "{project} exceeds the {}-documentor budget",
                Self::MAX_USES
            );
            let Term::NamedNode(processor) = &row["value"] else {
                bail!("{project} ga:documentor must identify an IRI")
            };
            processors.push(processor.clone());
        }
        processors.sort();
        let mut uses = Vec::with_capacity(processors.len());
        for processor in processors {
            ensure!(
                definitions.has_type(&processor, "DocumentorUse").await?,
                "documentor {processor} must be typed ga:DocumentorUse"
            );
            let kind = DocumentorKind::from_node(
                &definitions.node(&processor, "documentorType").await?,
            )?;
            uses.push(Self { processor, kind });
        }
        Ok(uses)
    }
}
