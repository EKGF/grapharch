//! Resource budgets shared across stages.

/// Maximum Markdown that one website page shows.
pub const PAGE_CONTENT_BYTES: usize = 1024 * 1024;
/// Maximum Markdown stored for one website page: what it shows, and the models
/// its class diagrams were drawn from.
pub const PAGE_STORED_BYTES: usize = 4 * PAGE_CONTENT_BYTES;
/// Maximum subjects of an RDF file that one website page documents.
pub const PAGE_SUBJECTS: usize = 1024;
/// Maximum explicit anchors of one website page. The page of a file can list
/// more terms than one page documents.
pub const PAGE_ANCHORS: usize = 8 * PAGE_SUBJECTS;
/// Maximum Markdown of one term's topic.
pub const FRAGMENT_BYTES: usize = 256 * 1024;
/// Maximum entries of one navigation tree, such as that of the header.
pub const NAVIGATION_ENTRIES: usize = 512;
/// Maximum collector uses one project may configure.
pub const COLLECTOR_USES: usize = 256;
/// Maximum size of one Fletcher diagram source.
pub const FLETCHER_MAX_SOURCE: usize = 128 * 1024;
/// Maximum Typst diagrams of one project: as many as a website shows of its
/// interactive ones. A drawing with a light and a dark version for wide and
/// narrow screens counts as four.
pub const FLETCHER_MAX_DIAGRAMS: usize = 256;
/// Maximum authored pages of one website: as many as discovery selects by
/// default, so that a repository it accepts has room for its pages.
pub const AUTHORED_MAX_PAGES: usize =
    crate::family_limits::DISCOVERED_SOURCES as usize / 4;
/// Most names of one thing, its other IRIs, that lead to its page.
pub const THING_NAMES: usize = 256;
/// Most addresses at which the IRIs of things lead to their pages.
pub const THING_ADDRESSES: usize = 65_536;
/// Maximum generated code-reference pages of one project.
pub const CODE_MAX_PAGES: usize = 8192;
/// Most generated pages of the use cases of one project and of their
/// stories, outcomes, personas and data elements before the parts of each
/// share a page.
pub const OBJECT_MAX_PAGES: usize = 8192;
/// Room for the other generated pages of one website, such as those of
/// datasets, schemas and specifications.
pub const OTHER_MAX_PAGES: usize = 2048;
/// Maximum pages of one website: authored, code, use case and other pages.
pub const WEBSITE_MAX_PAGES: usize =
    AUTHORED_MAX_PAGES + CODE_MAX_PAGES + OBJECT_MAX_PAGES + OTHER_MAX_PAGES;
