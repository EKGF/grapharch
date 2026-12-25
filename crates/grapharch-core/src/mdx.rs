//! MDX read as Markdown. JSX components and expressions are never run: the
//! Markdown within them is kept, the text they give their readers is shown,
//! and what cannot be shown is reported.
//!
//! The steps that follow read Markdown text, and one bad element may cost only
//! itself. So this is a scanner rather than a parser: it reads a page once from
//! start to end, and what does not parse as JSX is ordinary text.
mod attributes;
mod convert;
mod names;
mod report;
mod scan;
mod tags;
#[cfg(test)]
mod tests;
pub use {
    convert::{ComponentUse, MdxPage, Problem},
    names::{NamesOn, PageNames, SiteNames},
    report::UnresolvedNames,
};
