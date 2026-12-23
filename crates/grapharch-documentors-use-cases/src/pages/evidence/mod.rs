//! What a website's sources declare about data elements: their identifiers,
//! manifestations and the places each manifestation was seen.
mod markdown;
mod model;
mod query;

pub(super) use {
    markdown::{
        INDEX_ROUTE,
        identity,
        inventory,
        manifestations,
        printed,
        sightings,
    },
    model::Graph,
};
