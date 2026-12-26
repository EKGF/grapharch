//! The website catalog as the reference classifier's lookup.
use {
    super::{
        catalog::{Catalog, Page},
        site_registry::Destination,
        tab_routes::Link,
    },
    anyhow::Result,
    grapharch_core::{
        page::is_generated,
        reference::{LookupPage, ReferenceLookup, RemoteImageAccess},
        remote_image::Delivery,
    },
    url::Url,
};

/// The catalog seen from one referring page.
pub(super) struct PageLookup<'a> {
    pub(super) page:    &'a Page,
    pub(super) catalog: &'a Catalog,
}

impl PageLookup<'_> {
    fn prefix(&self) -> String {
        "../".repeat(self.page.route.matches('/').count())
    }

    fn route_of(&self, target: &Page) -> String {
        if target.id == self.page.id {
            "#".into()
        } else {
            format!("{}{}", self.prefix(), target.route)
        }
    }

    /// Whether `value`, a relative link, leads to a page of this website.
    pub(super) fn is_page(&self, value: &str) -> bool {
        Url::parse(&format!(
            "https://grapharch.invalid/{}",
            self.page.source
        ))
        .and_then(|base| base.join(value))
        .is_ok_and(|url| {
            self.target(url.path().trim_start_matches('/')).is_some()
        })
    }

    fn target(&self, path: &str) -> Option<&Page> {
        let catalog = self.catalog;
        // A generated page means the generated page of that path, and an
        // authored one means the file.
        let generated = is_generated(&self.page.id);
        catalog
            .moved
            .get(path)
            .filter(|_| generated)
            .or_else(|| catalog.sources.get(path))
            .or_else(|| catalog.routes.get(path))
            .or_else(|| {
                catalog
                    .routes
                    .get(&format!("{}/", path.trim_end_matches('/')))
            })
            .or_else(|| catalog.moved.get(path))
            // MDX websites leave the extension of a page out of links to it.
            .or_else(|| {
                ["mdx", "md"].into_iter().find_map(|extension| {
                    catalog.sources.get(&format!("{path}.{extension}"))
                })
            })
            .and_then(|id| catalog.pages.get(id))
    }

    /// The address of a tab of the page at `route`: its own, or the tab's
    /// anchor on the page when its tabs have none.
    fn tab_address(&self, route: &str, tab: &Link) -> String {
        let prefix = self.prefix();
        if self.catalog.claimed_tabs.contains(route) {
            format!("{prefix}{route}#{}", tab.anchor)
        } else {
            format!("{prefix}{route}{}/", tab.slug)
        }
    }

    fn tab_href(&self, value: &str) -> Result<Option<String>> {
        if self.catalog.tab_links.is_empty() {
            return Ok(None);
        }
        let local = if let Ok(url) = Url::parse(value) {
            self.catalog.bases.localize(&url)
        } else {
            let base = Url::parse(&format!(
                "https://grapharch.invalid/{}",
                self.page.source
            ))?;
            base.join(value)
                .ok()
                .filter(|url| {
                    url.host_str() == Some("grapharch.invalid") &&
                        url.query().is_none()
                })
                .map(|url| {
                    format!(
                        "{}{}",
                        url.path(),
                        url.fragment()
                            .map(|fragment| format!("#{fragment}"))
                            .unwrap_or_default()
                    )
                })
        };
        let Some(local) = local else { return Ok(None) };
        let (path, fragment) = local
            .split_once('#')
            .map_or((local.as_str(), None), |(path, fragment)| {
                (path, Some(fragment))
            });
        let path = path.trim_start_matches('/');
        if let Some(page) = self.target(path) &&
            let Some(fragment) = fragment &&
            let Some(tabs) = self.catalog.tab_links.get(&page.route) &&
            let Some(tab) = tabs
                .iter()
                .find(|tab| tab.anchor == fragment || tab.slug == fragment)
        {
            return Ok(Some(self.tab_address(&page.route, tab)));
        }
        let Some((parent, slug)) =
            path.trim_end_matches('/').rsplit_once('/').or_else(|| {
                (!path.is_empty()).then_some(("", path.trim_end_matches('/')))
            })
        else {
            return Ok(None);
        };
        let parent = if parent.is_empty() {
            String::new()
        } else {
            format!("{parent}/")
        };
        let Some(tab) = self
            .catalog
            .tab_links
            .get(&parent)
            .and_then(|tabs| tabs.iter().find(|tab| tab.slug == slug))
        else {
            return Ok(None);
        };
        if self.catalog.claimed_tabs.contains(&parent) {
            // Another page may have the address.
            return Ok(self
                .target(path)
                .is_none()
                .then(|| self.tab_address(&parent, tab)));
        }
        let heading = fragment.filter(|fragment| {
            *fragment != tab.anchor && *fragment != tab.slug
        });
        if heading.is_some_and(|heading| {
            !self
                .target(&parent)
                .is_some_and(|page| page.headings.contains(heading))
        }) {
            return Ok(None);
        }
        let anchor = heading
            .map(|heading| format!("#{heading}"))
            .unwrap_or_default();
        Ok(Some(format!(
            "{}{parent}{slug}/{anchor}",
            self.prefix()
        )))
    }
}

impl ReferenceLookup for PageLookup<'_> {
    fn rustdoc(
        &self,
        value: &str,
    ) -> grapharch_core::reference::Classification {
        self.catalog
            .rustdoc
            .classify(value, self.page, self.catalog)
    }

    fn semantic(&self, value: &str) -> Result<Option<String>> {
        if let Some(href) = self.tab_href(value)? {
            return Ok(Some(href));
        }
        let (page, catalog) = (self.page, self.catalog);
        if !catalog.relocated_sections.is_empty() {
            let base = Url::parse(&format!(
                "https://grapharch.invalid/{}",
                page.source
            ))?;
            if let Ok(resolved) = base.join(value) &&
                resolved.host_str() == Some("grapharch.invalid") &&
                resolved.query().is_none() &&
                let Some(anchor) = resolved.fragment() &&
                let Some(route) = catalog.relocated_sections.get(&(
                    resolved.path().trim_start_matches('/').into(),
                    anchor.into(),
                ))
            {
                return Ok(Some(format!("{}{route}", self.prefix())));
            }
        }
        if !catalog.repository_routes.is_empty() {
            let base = Url::parse(&format!(
                "https://grapharch.invalid/{}",
                page.source
            ))?;
            if let Ok(resolved) = base.join(value) &&
                resolved.host_str() == Some("grapharch.invalid") &&
                resolved.query().is_none() &&
                resolved.fragment().is_none() &&
                let Some(target) =
                    self.target(resolved.path().trim_start_matches('/')) &&
                let Some(route) =
                    catalog.repository_routes.get(target.id.as_str())
            {
                return Ok(Some(format!("{}{route}", self.prefix())));
            }
        }
        if let Some(href) = catalog
            .targets
            .resolve(value, &format!("{}index.html", page.route))?
        {
            return Ok(Some(href));
        }
        if let Some(target) =
            catalog.pages.get(value).filter(|target| !target.asset)
        {
            return Ok(Some(self.route_of(target)));
        }
        if let Some((id, anchor)) = catalog.subjects.get(value) {
            let target = &catalog.pages[id];
            return Ok(Some(
                if target.id == page.id {
                    format!("#{anchor}")
                } else {
                    format!("{}{}#{anchor}", self.prefix(), target.route)
                },
            ));
        }
        match catalog
            .references
            .get(&(page.id.as_str().into(), value.into()))
        {
            Some((_, _, Some(asset))) => {
                let Some(target) = catalog.pages.get(asset) else {
                    // A remote image that was not collected is decided by
                    // the remote image allowlist instead.
                    if url::Url::parse(value).is_ok_and(|url| {
                        matches!(url.scheme(), "http" | "https")
                    }) {
                        return Ok(None);
                    }
                    anyhow::bail!("image link asset is not selected")
                };
                Ok(Some(format!("{}{}", self.prefix(), target.route)))
            },
            Some((path, url, None)) if !catalog.sources.contains_key(path) => {
                Ok(Some(url.clone()))
            },
            _ => Ok(None),
        }
    }

    fn page(&self, path: &str, anchor: Option<&str>) -> Option<LookupPage> {
        let target = self.target(path)?;
        Some(LookupPage {
            route:  target.route.clone(),
            asset:  target.asset,
            anchor: anchor
                .filter(|_| !target.asset)
                .and_then(|anchor| target.anchor(anchor))
                .map(str::to_owned),
        })
    }

    fn own_site(&self, url: &Url) -> Option<String> {
        self.catalog.bases.localize(url)
    }

    fn term(&self, url: &Url) -> Option<String> {
        self.catalog.siblings.terms().href(url)
    }

    fn sibling(&self, url: &Url) -> Option<Result<String>> {
        let catalog = self.catalog;
        Some(Ok(match catalog.siblings.destination(url)? {
            Destination::Sibling(site) => site.into(),
            Destination::Local(source, anchor) => {
                let target = if source.is_empty() {
                    catalog
                        .routes
                        .get("")
                        .and_then(|id| catalog.pages.get(id))?
                } else {
                    catalog.pages.get(catalog.sources.get(&source)?)?
                };
                let anchor = match &anchor {
                    Some(anchor) => Some(target.anchor(anchor)?),
                    None => None,
                };
                let route = format!("{}{}", self.prefix(), target.route);
                let route = if route.is_empty() {
                    "./".to_owned()
                } else {
                    route
                };
                match anchor {
                    Some(anchor) => format!("{route}#{anchor}"),
                    None => route,
                }
            },
        }))
    }

    fn repository_file(
        &self,
        page: &str,
        link: &str,
    ) -> Option<Result<String>> {
        if let Some(elsewhere) = self
            .catalog
            .missing_files
            .get(&(page.to_owned(), link.to_owned()))
        {
            if let Some(target) = self.catalog.unbuilt.reached(page, link) {
                return Some(Err(anyhow::anyhow!(
                    "{link} leads to the target {target}, which was not built"
                )));
            }
            let hint = elsewhere.as_ref().map(|path| {
                format!(", but {path} does and may be the file that is meant")
            });
            return Some(Err(anyhow::anyhow!(
                "{link} does not exist in the repository at the build commit{}",
                hint.unwrap_or_default()
            )));
        }
        self.catalog
            .source_links
            .as_ref()
            .map(|links| links.href(page, link))
    }

    fn remote_image(&self, url: &Url) -> RemoteImageAccess {
        let policy = &self.catalog.remote_images;
        if !policy.allows(url) {
            RemoteImageAccess::Disallowed
        } else if policy.delivery() == Delivery::Vendor {
            RemoteImageAccess::Vendored
        } else {
            RemoteImageAccess::Linked
        }
    }
}
