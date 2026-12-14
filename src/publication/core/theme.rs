//! House styles are RDF resources identified by IRIs. A profile selects one
//! with `ga:theme`; a theme can refine another with `ga:baseTheme`, and every
//! chain ends at a built-in catalogue theme. Tokens are declarative values that
//! the renderer maps to Typst; supplied text is never evaluated as source.
mod cover;
mod keyword_style;
mod lineage;
mod pdf;
mod tokens;
mod values;

pub(crate) use {
    crate::publication::core::theme_builtin::Builtin,
    cover::{CoverBlock, CoverElement, DateFormat},
    keyword_style::KeywordStyle,
    lineage::Lineage,
    pdf::PdfTheme,
    values::{boolean, quote},
};
#[cfg(test)]
pub(crate) use {pdf::catalogue_typst, tokens::TOKENS};
