//! The Datasets subsection: the repository's DCAT catalogue as one index
//! page and one page per distribution.
mod catalog;
mod markdown;
mod pages;
pub(super) mod route;

pub(crate) use pages::document;
