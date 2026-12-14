//! Artifact inventory bounds of a website publication, derived from the
//! independent semantic producers. The website renderer checks its inventory
//! against them and publication ownership checks a website's manifest.
pub const PAGES: usize = 256 + grapharch_core::CODE_MAX_PAGES;
pub const ASSETS: usize = grapharch_core::family_limits::WEBSITE_ASSETS;
pub const PROJECTIONS: usize = 256;
pub const ALIASES: usize = 2048;
// Three base files; four bundled font and licence files with the embedded
// brand mark and favicon; two crawler indexes; three reports (quality,
// provenance, diagrams) and one quality report per declared chapter; one
// publication inventory; two search files; at most sixteen retained showcase
// introduction pages; the repository overview with one page per topic; and
// the sidebar interaction script.
pub const SHELL: usize = 3 +
    (4 + 2) +
    2 +
    (3 + grapharch_core::chapter::MAX_CHAPTERS) +
    1 +
    2 +
    16 +
    REPOSITORY_PAGES +
    1;
pub const REPOSITORY_PAGES: usize =
    1 + grapharch_core::repository::topic::Topic::ALL.len();
pub const MAX_ARTIFACTS: usize =
    // The common publisher adds its icon license and the companion PDF.
    PAGES +
        ASSETS +
        PROJECTIONS +
        ALIASES +
        SHELL +
        PAGES +
        REPOSITORY_PAGES +
        2;
