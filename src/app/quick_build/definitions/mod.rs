//! Publication definitions found by content in a zero-configuration build.
//! Any discovered RDF file that declares GraphArch publication resources is
//! configuration: it is never listed as data, and the specifications its
//! selected projects declare are built from the current commit and listed
//! in the Specs chapter.
mod build;
mod detect;
mod facts;
mod held;
mod own;
mod placement;
mod project;
mod publication;
mod render;
mod selection;
mod version;

pub use selection::CompetingDefinitions;
pub(super) use {
    detect::{DefinitionFiles, PublicationDefinitions},
    own::{OwnDefinitions, Statement},
    publication::DefinedPublication,
    version::VersionDeclaration,
};
