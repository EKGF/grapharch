//! The Specs chapter: the specifications a website publishes, each rendered
//! as its own edition, listed on generated card pages. A level with a single
//! choice is skipped: one specification lists its editions, and a single
//! edition is opened directly from the Specs tab.
mod data_links;
mod document;
mod layout;
mod page;

use grapharch_core::specs as model;
pub use {
    data_links::retain as retain_link,
    document::SpecificationListDocumentor,
};
