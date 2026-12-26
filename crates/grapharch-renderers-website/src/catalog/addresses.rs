//! Addresses that a page has, and the website wanted for something else.
use {
    super::{Catalog, Page},
    crate::website_file::WebsiteFile,
    anyhow::Result,
    grapharch_core::{placed_address::PlacedAddress, site_issue::SiteIssue},
    oxrdf::NamedNode,
    std::collections::HashMap,
};

impl Catalog {
    /// Report that `title` is not at its usual address, when an authored page
    /// or file has that.
    pub(crate) fn report_move(
        &self,
        title: &str,
        address: &PlacedAddress,
        target: &NamedNode,
    ) -> Result<()> {
        if address.is_moved() &&
            let Some(kept) = self.holder(address.usual())
        {
            self.issues.report(
                SiteIssue::MovedPage {
                    title: title.to_owned(),
                    route: address.usual().to_owned(),
                    moved: address.published().to_owned(),
                    kept:  kept.source.clone(),
                }
                .diagnostic(target),
            )?;
        }
        Ok(())
    }

    /// The page or file that leaves no room for a page or file at `address`.
    fn holder(&self, address: &str) -> Option<&Page> {
        let address = address.to_ascii_lowercase();
        self.pages.values().find(|page| {
            let route = page.route.to_ascii_lowercase();
            // One is a file with the name of a folder of the other.
            route == address ||
                !address.ends_with('/') &&
                    route.starts_with(&format!("{address}/")) ||
                page.asset && address.starts_with(&format!("{route}/"))
        })
    }

    /// Publish the tabs of a page at its own address only, when another page
    /// has the address of one of them, or the Repository chapter if the
    /// website has it.
    pub(super) fn release_claimed_tabs(
        &mut self,
        target: &NamedNode,
        repository: bool,
    ) -> Result<()> {
        // bounded: the pages of the website.
        let taken: HashMap<_, _> = self
            .pages
            .values()
            .filter(|page| !page.asset)
            .map(|page| (page.route.to_ascii_lowercase(), page))
            .collect();
        let mut claimed = Vec::new(); // bounded: the pages with tabs.
        for (route, tabs) in &self.tab_links {
            let Some((address, kept)) = tabs.iter().find_map(|tab| {
                let address = format!("{route}{}/", tab.slug);
                let kept = taken.get(&address.to_ascii_lowercase());
                kept.map(|page| Some(page.source.clone()))
                    .or_else(|| WebsiteFile::at(&address).map(|_| None))
                    .or_else(|| {
                        (repository && self.repository.has(&address))
                            .then(|| Some("the Repository chapter".to_owned()))
                    })
                    .map(|kept| (address, kept))
            }) else {
                continue;
            };
            claimed.push((route.clone(), SiteIssue::ClaimedTabAddress {
                path: taken[&route.to_ascii_lowercase()].source.clone(),
                route: address,
                kept,
            }));
        }
        for (route, issue) in claimed {
            self.claimed_tabs.insert(route);
            self.issues.report(issue.diagnostic(target))?;
        }
        Ok(())
    }
}
