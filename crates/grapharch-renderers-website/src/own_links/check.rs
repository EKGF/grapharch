//! Follow every link that spells out an address of the website.
use {
    super::{
        super::catalog::Catalog,
        anchors::AnchoredPage,
        beside::Beside,
        issue::{DeadAddress, Problem},
        published::{Place, Published},
    },
    anyhow::Result,
    grapharch_core::{output::OutputAddress, reference::ReferenceForm},
    grapharch_render_engine::model::Plan,
    percent_encoding::percent_decode_str,
    std::{collections::BTreeMap, path::Path},
};

/// The largest page whose headings are read. No generated page is larger.
const MAX_PAGE_BYTES: usize = 64 * 1024 * 1024;

/// Addresses that lead nowhere, by what the links to them have in common.
// bounded: the recorded references of the website.
type Dead = BTreeMap<String, DeadAddress>;

/// The links of the website's pages to its own address.
pub(in super::super) struct OwnLinks<'a> {
    plan:    &'a Plan,
    catalog: &'a Catalog,
    beside:  Beside,
}

impl<'a> OwnLinks<'a> {
    pub(in super::super) async fn read(
        plan: &'a Plan,
        catalog: &'a Catalog,
    ) -> Result<Self> {
        Ok(Self {
            plan,
            catalog,
            beside: Beside::read(plan, catalog).await?,
        })
    }

    /// Report the links that lead to none of `files` and `redirects`, or to a
    /// heading that a page in `stage` does not have.
    pub(in super::super) async fn check<'f>(
        &self,
        files: impl Iterator<Item = &'f str>,
        redirects: impl Iterator<Item = &'f str>,
        stage: &Path,
    ) -> Result<()> {
        let links = self.catalog.recorder.own_site_links()?;
        if links.is_empty() {
            return Ok(());
        }
        let planned = self.planned().await?;
        let mut published = Published::new(files, redirects);
        published.plan(planned.iter().map(String::as_str));
        let mut dead = Dead::new();
        // The anchors that links name, by the file of the page.
        let mut anchors = BTreeMap::<String, Dead>::new(); // bounded: as `Dead`.
        for link in &links {
            let (ReferenceForm::Absolute(url) |
            ReferenceForm::SchemeRelative(url)) =
                ReferenceForm::parse(&link.original)
            else {
                continue;
            };
            let Some((base, path)) = self.catalog.bases.locate(&url) else {
                continue;
            };
            let path = percent_decode_str(path).decode_utf8_lossy();
            let (group, key, place, problem) = match published.at(&path) {
                Place::Redirect | Place::Planned => continue,
                Place::File(file) => {
                    let anchor =
                        percent_decode_str(url.fragment().unwrap_or_default())
                            .decode_utf8_lossy();
                    if !AnchoredPage::is_named(&anchor) {
                        continue;
                    }
                    let place = format!("{path}#{anchor}");
                    (
                        anchors.entry(file).or_default(),
                        anchor.into_owned(),
                        place,
                        Problem::Heading,
                    )
                },
                Place::Missing(missing) => {
                    if let Some(target) = self.catalog.unbuilt.at(&path) {
                        (
                            &mut dead,
                            target.as_str().to_owned(),
                            path.into_owned(),
                            Problem::Unbuilt(target.clone()),
                        )
                    } else if self.beside.has(&path, &missing) {
                        continue;
                    } else {
                        (
                            &mut dead,
                            missing.clone(),
                            missing.clone(),
                            Problem::Missing(missing),
                        )
                    }
                },
            };
            group
                .entry(key)
                .or_insert_with(|| {
                    DeadAddress::new(
                        format!("{base}{place}"),
                        problem,
                        self.catalog
                            .reference_lines
                            .place(&link.source, &link.original),
                    )
                })
                .count();
        }
        for (file, mut named) in anchors {
            Self::retain_missing(&stage.join(&file), &mut named).await?;
            dead.extend(named.into_iter().map(|(anchor, address)| {
                (format!("{file}#{anchor}"), address)
            }));
        }
        for address in dead.values() {
            self.catalog.issues.report(address.diagnostic())?;
        }
        Ok(())
    }

    /// What the build publishes beneath the website, by its path there.
    // bounded: the build's outputs.
    async fn planned(&self) -> Result<Vec<String>> {
        let site = OutputAddress::directory(&self.plan.destination)?;
        Ok(
            OutputAddress::planned(&self.plan.dataset, &self.plan.project)
                .await?
                .iter()
                .filter_map(|output| {
                    output.as_str().strip_prefix(site.as_str())
                })
                .filter(|path| !path.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    }

    /// Keep the anchors in `named` that the page `file` does not have. Those of
    /// a file that is no page, or is not written yet, cannot be told.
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
        named.retain(|anchor, _| !page.has(anchor));
        Ok(())
    }
}
