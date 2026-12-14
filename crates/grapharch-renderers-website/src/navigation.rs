//! Independent target-specific navigation; pages remain content identities.
mod context;
mod entry;
mod footer;
mod navigations;
mod region;
mod sections;
mod tree;

pub(super) use {navigations::Navigations, region::NavigationRegion};
