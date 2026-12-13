//! The one short description of a documented project, shared by the website
//! footer and the companion PDF's title page. Read from the pinned graph in
//! this order: the profile's (or site overlay's) `ga:tagline`, then its
//! `dct:description`, then the repository facts' description, which discovery
//! takes from the package manifest, else the forge, else the README's
//! opening summary.
use {
    super::model::Plan,
    anyhow::{Result, bail},
    oxrdf::{NamedNode, Term},
};

const DOAP_SHORTDESC: &str = "http://usefulinc.com/ns/doap#shortdesc";
const DCT_DESCRIPTION: &str = "http://purl.org/dc/terms/description";

/// A non-empty, single-line project description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::publication::renderers) struct ProjectDescription(String);

impl ProjectDescription {
    pub(in crate::publication::renderers) async fn read(
        plan: &Plan,
    ) -> Result<Option<Self>> {
        let view = &plan.source;
        let mut candidates = vec![
            view.optional(&plan.profile, "tagline").await?,
            view.optional_by(
                &plan.profile,
                &NamedNode::new_unchecked(DCT_DESCRIPTION),
            )
            .await?,
        ]; // bounded: three candidates.
        match view.optional(&plan.project, "softwareProject").await? {
            Some(Term::NamedNode(software)) => {
                candidates.push(
                    view.optional_by(
                        &software,
                        &NamedNode::new_unchecked(DOAP_SHORTDESC),
                    )
                    .await?,
                );
            },
            Some(_) => bail!("softwareProject must be an IRI"),
            None => {},
        }
        for candidate in candidates.into_iter().flatten() {
            let Term::Literal(value) = candidate else {
                bail!("a project description must be a literal")
            };
            if let Some(description) = Self::new(value.value()) {
                return Ok(Some(description));
            }
        }
        Ok(None)
    }

    fn new(value: &str) -> Option<Self> {
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        (!value.is_empty()).then_some(Self(value))
    }

    pub(in crate::publication::renderers) fn as_str(&self) -> &str { &self.0 }
}
