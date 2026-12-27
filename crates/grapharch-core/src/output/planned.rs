//! The addresses of everything a build planned to publish.
use {
    super::address::OutputAddress,
    crate::{dataset::Dataset, view::RevisionView},
    anyhow::{Result, bail},
    oxrdf::{NamedNode, Term},
};

/// Records the plan of the outputs of a build.
pub const OUTPUT_PLANNER: &str = "urn:grapharch:output-planner";

impl OutputAddress {
    /// The address of every output that the build in `dataset` planned for
    /// `project`; none when it planned nothing.
    // bounded: the build's outputs.
    pub async fn planned(
        dataset: &Dataset,
        project: &NamedNode,
    ) -> Result<Vec<Self>> {
        let plan = dataset
            .snapshot_planned_by(project.as_str(), OUTPUT_PLANNER)
            .await?;
        let view = RevisionView::new(dataset.clone(), plan);
        let mut outputs = view.objects(project, "plannedOutput").await?;
        let mut addresses = Vec::new(); // bounded: as the result.
        while let Some(row) = outputs.next().await? {
            let Term::NamedNode(output) = &row["value"] else {
                bail!("a planned output must be an IRI")
            };
            let path = view.text(output, "outputPath").await?;
            addresses.push(
                if path.ends_with('/') {
                    Self::directory(&path)?
                } else {
                    Self::file(&path)?
                },
            );
        }
        Ok(addresses)
    }
}
