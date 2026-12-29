//! The classes whose instances have pages in the Use cases and Data
//! chapters.
use {
    super::vocabulary::{DATA_ELEMENT, STORY, USE_CASE},
    anyhow::Result,
    grapharch_core::{use_cases::dataset_iri, view::RevisionView},
    oxrdf::NamedNode,
};

const OUTCOME: &str = "https://ekgf.org/ontology/outcome#Outcome";
const PERSONA: &str = "https://ekgf.org/ontology/persona#Persona";

/// The classes whose instances need no other page.
pub struct ClassesWithPages {
    // bounded: the kinds of thing.
    pub classes:   Vec<NamedNode>,
    /// Whether the project has use cases.
    pub use_cases: bool,
}

impl ClassesWithPages {
    /// The classes for `project`: without use cases only data elements have
    /// pages.
    pub async fn read(view: &RevisionView, project: &str) -> Result<Self> {
        let use_cases = view
            .has_type(&dataset_iri(project), "UseCaseDataset")
            .await?;
        let of_use_cases = [USE_CASE, STORY, OUTCOME, PERSONA];
        Ok(Self {
            classes: of_use_cases
                .into_iter()
                .filter(|_| use_cases)
                .chain([DATA_ELEMENT])
                .map(NamedNode::new_unchecked)
                .collect(),
            use_cases,
        })
    }
}
