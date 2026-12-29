//! Artifact inventory bounds of a website publication, derived from the
//! independent semantic producers. The website renderer checks its inventory
//! against them and publication ownership checks a website's manifest.
pub const PAGES: usize = grapharch_core::WEBSITE_MAX_PAGES;
pub const ASSETS: usize = grapharch_core::family_limits::WEBSITE_ASSETS;
pub const PROJECTIONS: usize = 256;
/// The former addresses that authors state, and those made of the IRIs of
/// things.
pub const ALIASES: usize = 2048 + grapharch_core::limits::THING_ADDRESSES;
// Three base files; four bundled font and licence files with the embedded
// brand mark and favicon; two crawler indexes; three reports (quality,
// provenance, diagrams) and one quality report per declared chapter; one
// publication inventory; two search files; at most sixteen retained showcase
// introduction pages; the repository overview with one page per topic; and
// the page script and the sidebar interaction script.
pub const SHELL: usize = 3 +
    (4 + 2) +
    2 +
    (3 + grapharch_core::chapter::MAX_CHAPTERS) +
    1 +
    2 +
    16 +
    REPOSITORY_PAGES +
    2;
/// Files with a part that pages have in common, such as a menu. A page whose
/// part is one more has the whole part itself.
pub const PAGE_PARTS: usize = 4096;
/// Files with the texts that search shows of a large website: the content of a
/// publication in files of 256 KiB, and the last of them.
pub const SEARCH_TEXTS: usize = 1024;
/// Files an ontology page publishes beside itself: its original and one per
/// other RDF and OWL 2 serialization.
pub const ONTOLOGY_DOWNLOADS_PER_PAGE: usize = 12;
/// Ontology pages that publish downloads; the full FIBO family has 296.
pub const ONTOLOGY_DOWNLOAD_PAGES: usize = 512;
pub const REPOSITORY_PAGES: usize =
    1 + grapharch_core::repository::topic::Topic::ALL.len();
pub const MAX_ARTIFACTS: usize =
    // The common publisher adds its icon license and the companion PDF.
    PAGES +
        ASSETS +
        PROJECTIONS +
        ALIASES +
        SHELL +
        ONTOLOGY_DOWNLOAD_PAGES * ONTOLOGY_DOWNLOADS_PER_PAGE +
        PAGES +
        REPOSITORY_PAGES +
        PAGE_PARTS +
        SEARCH_TEXTS +
        2;
/// Files and directories of the largest publication: each page has its own
/// directory, and one more when it is a part of another page.
pub const FILESYSTEM_ENTRIES: usize = {
    let family = grapharch_core::family_limits::PUBLICATION_FILES;
    3 * if MAX_ARTIFACTS > family {
        MAX_ARTIFACTS
    } else {
        family
    }
};
