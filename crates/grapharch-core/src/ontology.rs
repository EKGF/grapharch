//! GraphArch ontology sources that stages outside `core` compile in. The
//! published originals live in `docs/other/ontology`; this crate packages a
//! byte-identical copy in `ontology/`.

/// The publication vocabulary.
pub const PUBLICATION: &str = include_str!("../ontology/publication.ttl");

/// The showcase runner catalogue.
pub const SHOWCASE_RUNNERS: &str =
    include_str!("../ontology/showcase-runners.ttl");

/// The MkDocs import mapping.
pub const MKDOCS_IMPORT: &str = include_str!("../ontology/mkdocs-import.ttl");
