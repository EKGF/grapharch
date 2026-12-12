//! The specifications a project publishes, read from the KG by the Specs
//! documentor and the website renderer alike.

mod model;
mod route;

pub(crate) use {
    model::{Edition, OntologyCounts, Specification, Specifications},
    route::EditionRoute,
};
