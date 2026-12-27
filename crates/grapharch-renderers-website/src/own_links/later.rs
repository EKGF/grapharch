//! The links to what the build writes after the website, once it is written.
use {
    super::{
        beside::Beside,
        findings::Findings,
        published::{Place, Published},
    },
    anyhow::Result,
    grapharch_core::diagnostics::Diagnostic,
    grapharch_render_engine::Publication,
    std::{collections::BTreeMap, path::Path},
};

/// Check the links that waited for the rest of `website`, and return their
/// quality issues. Everything of the build must be in its folder.
// bounded: the issue budget of a publication.
pub async fn check_later_links(
    website: &mut Publication,
) -> Result<Vec<Diagnostic>> {
    let Some(links) = website.later_links.take() else {
        return Ok(Vec::new());
    };
    let site = website.directory.as_path();
    let published = Published::new(
        website.manifest.files.iter().map(String::as_str),
        std::iter::empty(),
    );
    let mut unlisted = Unlisted { site, known: BTreeMap::new() };
    let mut findings = Findings::default();
    let mut reader = links.read().await?;
    while let Some(link) = reader.next().await? {
        match published.at(&link.path) {
            Place::Redirect | Place::Planned => {},
            Place::File(file) => findings.page(link, file),
            Place::Missing(missing) => {
                if !Beside::is_version(&link.path, &missing) &&
                    !unlisted.has(&link.path).await?
                {
                    findings.missing(link, missing);
                }
            },
        }
    }
    findings.report(site, &links.ledger).await?;
    links.ledger.issues()
}

/// Files in the folder of a website that its manifest does not list.
struct Unlisted<'a> {
    site:  &'a Path,
    /// The answers so far, by path.
    // bounded: the recorded references of the website.
    known: BTreeMap<String, bool>,
}

impl Unlisted<'_> {
    async fn has(&mut self, path: &str) -> Result<bool> {
        if let Some(known) = self.known.get(path) {
            return Ok(*known);
        }
        let mut found = false;
        for name in Published::names(path) {
            found = found ||
                async_fs_io::metadata(self.site.join(name))
                    .await
                    .is_ok_and(|data| data.is_file());
        }
        self.known.insert(path.to_owned(), found);
        Ok(found)
    }
}
