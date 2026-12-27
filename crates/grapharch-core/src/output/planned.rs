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
    /// `project`, and its further addresses; none when it planned nothing.
    // bounded: the build's outputs and the aliases of each.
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
            addresses.push(Self::stated(
                &view.text(output, "outputPath").await?,
            )?);
            let mut further = view.objects(output, "furtherPath").await?;
            while let Some(row) = further.next().await? {
                let Term::Literal(path) = &row["value"] else {
                    bail!("a further path of an output must be a text")
                };
                addresses.push(Self::stated(path.value())?);
            }
        }
        Ok(addresses)
    }

    /// The address that the plan states as `path`.
    fn stated(path: &str) -> Result<Self> {
        if path.ends_with('/') {
            Self::directory(path)
        } else {
            Self::file(path)
        }
    }
}
