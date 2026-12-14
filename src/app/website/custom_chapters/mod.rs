//! A configured website's own chapters: `ga:Chapter` and `ga:Section`
//! declarations in its definitions, whose sections name the authored pages
//! they hold with `ga:sectionPath`. Problems are quality issues with a
//! fallback; the accepted chapters become `ga:CustomChapter` facts that
//! the chapter catalogue reads beside the built-in chapters.
mod bind;
mod declaration;
mod placement;

pub(super) use bind::CustomChapters;
