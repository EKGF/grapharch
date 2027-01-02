//! Stylesheets, Typst sources and compiler sources that several renderer
//! suites embed: each suite crate reads them here instead of including files
//! of another crate.

/// Callout styles of every HTML rendering.
pub const CALLOUTS_CSS: &str = include_str!("callouts.css");

/// Diagram figure styles of every HTML rendering.
pub const DIAGRAMS_CSS: &str = include_str!("diagrams.css");

/// Inline code styles of every HTML rendering.
pub const INLINE_CODE_CSS: &str = concat!(
    include_str!("inline-code.css"),
    include_str!("elements.css")
);

/// Provenance panel styles of every HTML rendering.
pub const PROVENANCE_CSS: &str = include_str!("provenance.css");

/// Ontology card styles of websites and specifications.
pub const ONTOLOGY_CARD_CSS: &str = include_str!("ontology_card.css");

/// Bookshelf styles of module books.
pub const BOOKSHELF_CSS: &str = include_str!("bookshelf.css");

/// The Typst theme every PDF imports.
pub const TYPST_THEME: &str = include_str!("typst/theme.typ");

/// The sources whose change invalidates prepared book compiler jobs.
pub const COMPILER_SOURCES: [&str; 2] = [
    include_str!("compile_engine.rs"),
    include_str!("pdf_standard.rs"),
];
