//! House styles are RDF resources identified by IRIs. A profile selects one
//! with `ga:theme`; a theme can refine another with `ga:baseTheme`, and every
//! chain ends at a built-in catalogue theme. Tokens are declarative values that
//! the renderer maps to Typst; supplied text is never evaluated as source.
mod cover;
mod keyword_style;
mod lineage;
#[cfg(test)]
mod offered_tests;
mod pdf;
mod tokens;
mod values;

pub(crate) use keyword_style::KeywordStyle;
pub use {
    crate::theme_builtin::Builtin,
    cover::{CoverBlock, CoverElement, DateFormat},
    lineage::Lineage,
    pdf::{PdfTheme, catalogue_typst},
    tokens::TOKENS,
    values::{boolean, quote},
};
