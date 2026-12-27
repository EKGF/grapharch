//! The links that seem to lead nowhere, by what they have in common.
use {
    super::{
        anchors::AnchoredPage,
        issue::{DeadAddress, Problem},
    },
    anyhow::Result,
    grapharch_core::build_policy::IssueLedger,
    grapharch_render_engine::later_links::OwnLink,
    oxrdf::NamedNode,
    std::{collections::BTreeMap, path::Path},
};

/// The largest page whose headings are read. No generated page is larger.
const MAX_PAGE_BYTES: usize = 64 * 1024 * 1024;

/// Addresses that lead nowhere, by what the links to them have in common.
// bounded: the recorded references of the website.
type Dead = BTreeMap<String, DeadAddress>;

#[derive(Default)]
pub(super) struct Findings {
    dead:    Dead,
    /// The anchors that links name, by the file of the page.
    // bounded: as `Dead`.
    anchors: BTreeMap<String, Dead>,
}

impl Findings {
    /// `link` leads into `target`, which could not be built.
    pub(super) fn unbuilt(&mut self, link: OwnLink, target: &NamedNode) {
        let place = link.path.clone();
        Self::count(
            &mut self.dead,
            target.as_str().to_owned(),
            &place,
            Problem::Unbuilt(target.clone()),
            link,
        );
    }

    /// The first part of the path of `link` that does not exist is `missing`.
    pub(super) fn missing(&mut self, link: OwnLink, missing: String) {
        Self::count(
            &mut self.dead,
            missing.clone(),
            &missing.clone(),
            Problem::Missing(missing),
            link,
        );
    }

    /// `link` leads to the page `file`, which may lack the heading.
    pub(super) fn page(&mut self, link: OwnLink, file: String) {
        if AnchoredPage::is_named(&link.fragment) {
            let place = format!("{}#{}", link.path, link.fragment);
            Self::count(
                self.anchors.entry(file).or_default(),
                link.fragment.clone(),
                &place,
                Problem::Heading,
                link,
            );
        }
    }

    fn count(
        group: &mut Dead,
        key: String,
        place: &str,
        problem: Problem,
        link: OwnLink,
    ) {
        group
            .entry(key)
            .or_insert_with(|| {
                DeadAddress::new(format!("{}{place}", link.base), problem)
            })
            .count(link.origin);
    }

    /// Read each page of `site` that links name a heading of, once, and
    /// report what is missing.
    pub(super) async fn report(
        mut self,
        site: &Path,
        issues: &IssueLedger,
    ) -> Result<()> {
        for (file, mut named) in self.anchors {
            Self::retain_missing(&site.join(&file), &mut named).await?;
            self.dead.extend(named.into_iter().map(|(anchor, address)| {
                (format!("{file}#{anchor}"), address)
            }));
        }
        for address in self.dead.values() {
            issues.report(address.diagnostic())?;
        }
        Ok(())
    }

    /// Keep the anchors in `named` that the page `file` does not have. Those of
    /// a file that is no page, or that leads to another one, cannot be told.
    async fn retain_missing(file: &Path, named: &mut Dead) -> Result<()> {
        let page = file.extension().is_some_and(|name| name == "html") &&
            async_fs_io::metadata(file)
                .await
                .is_ok_and(|data| data.len() <= MAX_PAGE_BYTES as u64);
        if !page {
            named.clear();
            return Ok(());
        }
        let bytes = async_fs_io::read_bounded(file, MAX_PAGE_BYTES).await?;
        let html = String::from_utf8_lossy(&bytes);
        let page = AnchoredPage::new(&html);
        if page.redirects() {
            named.clear();
        }
        named.retain(|anchor, _| !page.has(anchor));
        Ok(())
    }
}
