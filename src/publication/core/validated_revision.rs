//! Whether a revision was validated for a project, read without current
//! sources, so a renderer can trust a historical plan's input revision.
use {
    crate::publication::core::{
        dataset::{CONTROL, Dataset},
        namespace::term,
    },
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Quad},
};

/// Validation records of one dataset.
pub(crate) struct ValidatedRevision {
    dataset: Dataset,
}

impl ValidatedRevision {
    /// Attach to the dataset holding the validation records.
    pub(crate) fn new(dataset: Dataset) -> Self { Self { dataset } }

    /// Validate a historical publication revision without requiring current
    /// sources.
    pub(crate) async fn require(
        &self,
        project: &str,
        revision: &NamedNode,
    ) -> Result<()> {
        let project = NamedNode::new(project)?;
        let revision = revision.clone();
        self.dataset
            .run(move |store| {
                ensure!(
                    store.contains(
                        Quad::new(
                            revision,
                            term("validatedFor"),
                            project,
                            NamedNode::new_unchecked(CONTROL)
                        )
                        .as_ref()
                    )?,
                    "revision has not been validated for this project"
                );
                Ok(())
            })
            .await
    }
}
