//! Links that spell out the public address of the website itself, and those of
//! its header, footer and navigation.
//!
//! Such a link leads to a page, file or heading of the website, so the build
//! can check it without any network. It is checked once the website is
//! written, against everything that the build publishes. A link to what is
//! written later, such as a specification, waits until that is there. What is
//! published beside the website is left alone: other targets, versions and
//! previews, registered websites, and folders named with
//! `ga:publishedSeparately`.
mod anchors;
mod beside;
mod check;
mod findings;
mod issue;
mod later;
mod link;
mod published;
mod version_folder;

pub(super) use check::OwnLinks;
pub use later::check_later_links;
