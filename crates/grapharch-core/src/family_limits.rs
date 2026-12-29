//! Coordinated finite budgets for large ontology-family publications.
//! Keep resources, fragments, links and output content in the same size class:
//! increasing one stage must not merely move the failure to the next stage.
pub const FAMILY_RESOURCES: usize = 32_768;
/// Most source files one discovery may select.
pub const DISCOVERED_SOURCES: u64 = 65_536;
/// Most fragments of one publication. Each subject of an RDF file and each
/// page is at least one, so a repository has many more of them than files.
/// Memory and time follow the fragments there are, not this number.
pub const PUBLICATION_ENTRIES: u64 = 131_072;
/// Most Markdown of all pages of one publication, in bytes.
///
/// Two conditions decide it, for the largest public ontology that GraphArch
/// is measured with, FIBO, whose website holds as much text as this allows or
/// nearly so. Building it takes less than 3 GiB of memory, because a build
/// must also run on a small machine. The website takes less than 1 GB,
/// because that is the most GitHub Pages publishes.
pub const PUBLICATION_CONTENT_BYTES: u64 = 192 * 1024 * 1024;
pub const LINK_INDEX_ENTRIES: usize = 262_144;
pub const SPECIFICATION_PAGES: usize = 8192;
pub const PUBLICATION_FILES: usize = SPECIFICATION_PAGES * 5 + 260;
pub const SPECIFICATION_ANCHORS: usize = 524_288;
pub const SPECIFICATION_LINKS: usize = 2_097_152;
pub const TYPST_SOURCE_BYTES: u64 = 256 * 1024 * 1024;
/// The Typst source of one PDF that is compiled. Compiling takes 0.5 GB of
/// memory per megabyte of prose and 1.1 GB per megabyte of link tables, so
/// this keeps a build of prose below 10 GB and one of tables below 20 GB.
pub const PDF_SOURCE_BYTES: u64 = 16 * 1024 * 1024;
pub const ARTIFACT_BYTES: u64 = 128 * 1024 * 1024;
pub const RETAINED_ASSET_BYTES: u64 = 512 * 1024 * 1024;
// A website combines two independently bounded producers. Retained showcase
// output files do not consume the authored-image allowance.
pub const AUTHORED_ASSETS: usize = 256;
pub const GALLERY_ARTIFACTS: usize = 4096;
// One showcase takes at most half of each budget of the gallery, so a
// repository that grows leaves room for the others.
pub const SHOWCASE_ARTIFACTS: usize = GALLERY_ARTIFACTS / 2;
pub const SHOWCASE_BYTES: u64 = RETAINED_ASSET_BYTES / 2;
pub const WEBSITE_ASSETS: usize = AUTHORED_ASSETS + GALLERY_ARTIFACTS;
pub const REFERENCE_INDEX_BYTES: usize = 64 * 1024 * 1024;
pub const SOURCE_TYPE_ASSERTIONS: usize = 262_144;

// Fail compilation when a stage budget becomes smaller than the structures
// that an accepted family can generate.
const _: () = {
    assert!(FAMILY_RESOURCES >= 16_283 + 296);
    assert!(PUBLICATION_ENTRIES as usize >= FAMILY_RESOURCES * 2);
    assert!(PUBLICATION_ENTRIES >= DISCOVERED_SOURCES * 2);
    assert!(LINK_INDEX_ENTRIES >= PUBLICATION_ENTRIES as usize * 2);
    assert!(SPECIFICATION_ANCHORS >= PUBLICATION_ENTRIES as usize * 4);
    assert!(SPECIFICATION_LINKS >= SPECIFICATION_ANCHORS * 4);
};
