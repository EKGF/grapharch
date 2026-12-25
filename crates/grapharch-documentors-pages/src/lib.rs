//! Pages Documentor Suite: generated Code, Data, dataset, schema,
//! specification and chapter pages.

pub mod chapters;
pub mod code;
pub mod datasets;
pub mod file_homes;
pub mod file_labels;
pub mod schemas;
pub mod specs;

pub use {
    chapters::ChapterLandingDocumentor,
    code::CodePagesDocumentor,
    datasets::DatasetPagesDocumentor,
    schemas::SchemaPagesDocumentor,
    specs::SpecificationListDocumentor,
};
