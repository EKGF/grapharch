//! Publication definitions found by content in a zero-configuration build.
//! Any discovered RDF file that declares GraphArch publication resources is
//! configuration: it is never listed as data, and the specifications its
//! selected projects declare are built from the current commit and listed
//! in the Specs chapter.
mod aliases;
mod build;
mod detect;
mod facts;
mod held;
mod named_images;
mod nested;
mod own;
mod placement;
mod places;
mod previews;
mod project;
mod publication;
mod render;
mod revision;
mod selection;
mod site_target;

pub(super) use {
    detect::{
        DefinitionFile,
        DefinitionFiles,
        FileContent,
        PublicationDefinitions,
    },
    nested::NestedRepositories,
    own::{OwnDefinitions, Statement},
    previews::{
        ContentRepository,
        FailedPreview,
        FailedPreviews,
        RevisionReport,
    },
    publication::DefinedPublication,
    revision::RetiredVersions,
    site_target::SiteTarget,
};
