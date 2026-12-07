//! How a site groups its ontology PDFs. The smallest PDF covers one ontology
//! IRI with all of its files; the ontologies of a known vocabulary family
//! are grouped up to their module, then their family, while the group's
//! estimated size stays within a bound. The decision is pure
//! ([`PdfPlan::decide`]); the grouped editions are rendered elsewhere.
mod edition;
mod plan;
mod policy;
mod record;
mod site;

#[cfg(test)]
mod tests;

pub(crate) use policy::PdfPolicy;
pub(super) use site::SitePdfs;
#[cfg(test)]
use {
    plan::{Candidate, PdfPlan},
    policy::PdfGranularity,
};
