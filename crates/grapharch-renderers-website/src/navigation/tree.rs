//! One authored navigation tree: entries ordered beneath their parents.
use {
    super::{
        super::catalog::Catalog,
        entry::{Entry, Shown, label},
        region::{EmptyNavigationRegion, NavigationRegion},
    },
    anyhow::{Result, ensure},
    grapharch_core::limits::NAVIGATION_ENTRIES,
    grapharch_render_engine::{
        markup::html_escape as esc,
        model::{Plan, node},
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

pub(super) struct Tree {
    pub(super) title:    String,
    pub(super) entries:  BTreeMap<String, Entry>,
    pub(super) children: BTreeMap<Option<String>, Vec<String>>,
    /// Whether entries are missing, because their pages are.
    pub(super) partial:  bool,
}
impl Tree {
    /// The tree `id`, or nothing when the pages of all its entries are left
    /// out of the website.
    pub(super) async fn read(
        plan: &Plan,
        catalog: &Catalog,
        id: &NamedNode,
        region: NavigationRegion,
    ) -> Result<Option<Self>> {
        let title = label(plan, id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("navigation requires a title"))?;
        let mut entries = BTreeMap::new(); // bounded: 512 entries per navigation.
        let mut copies = Vec::new(); // bounded: the same 512 entries.
        let mut left_out = BTreeSet::new(); // bounded: the same 512 entries.
        let mut rows = plan.source.objects(id, "navigationEntry").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                entries.len() < NAVIGATION_ENTRIES,
                "navigation exceeds {NAVIGATION_ENTRIES} entries"
            );
            let entry = node(&row["value"])?;
            let id = entry.as_str().to_owned();
            let entry = match Entry::read(plan, catalog, entry).await? {
                Shown::Declared(entry) => entry,
                Shown::Copy(entry) => {
                    copies.push(id.clone());
                    entry
                },
                Shown::LeftOut(entry) => {
                    left_out.insert(id.clone());
                    entry
                },
            };
            entries.insert(id, entry);
        }
        let partial = !left_out.is_empty();
        copies.sort();
        for copy in copies {
            if entries.iter().any(|(id, entry)| {
                *id != copy &&
                    !left_out.contains(id) &&
                    entry.page == entries[&copy].page
            }) {
                left_out.insert(copy);
            }
        }
        left_out.extend(
            entries
                .iter()
                .filter(|(_, entry)| {
                    entry.page.as_ref().is_some_and(|page| {
                        catalog.repository_routes.contains_key(page)
                    })
                })
                .map(|(id, _)| id.clone()),
        );
        if !left_out.is_empty() {
            Self::remove(&mut entries, &left_out)?;
        }
        if entries.is_empty() {
            if partial {
                return Ok(None);
            }
            return Err(EmptyNavigationRegion {
                region,
                navigation: id.clone(),
            }
            .into());
        }
        let mut children: BTreeMap<Option<String>, Vec<String>> =
            BTreeMap::new(); // bounded: same 512 entries.
        for (id, entry) in &entries {
            if let Some(parent) = &entry.parent {
                ensure!(
                    entries.contains_key(parent),
                    "navigation parent is outside this tree: {parent}"
                );
            }
            let mut chain = BTreeSet::new(); // bounded: maximum depth 16.
            let mut current = Some(id.as_str());
            while let Some(id) = current {
                ensure!(chain.insert(id), "navigation cycle at {id}");
                ensure!(chain.len() <= 16, "navigation exceeds depth 16");
                current =
                    entries.get(id).and_then(|entry| entry.parent.as_deref());
            }
            children
                .entry(entry.parent.clone())
                .or_default()
                .push(id.clone());
        }
        for siblings in children.values_mut() {
            siblings.sort_by_key(|id| entries[id].order);
            for pair in siblings.windows(2) {
                ensure!(
                    entries[&pair[0]].order != entries[&pair[1]].order,
                    "navigation siblings require distinct orders"
                );
            }
        }
        for (id, entry) in &entries {
            ensure!(
                entry.href.is_some() ||
                    children.contains_key(&Some(id.clone())),
                "navigation section without a destination requires children"
            );
        }
        Ok(Some(Self { title, entries, children, partial }))
    }

    /// Take the entries `left_out` out of the tree. One with other entries
    /// beneath it stays, without a destination. A section whose entries are
    /// all left out goes with them.
    fn remove(
        entries: &mut BTreeMap<String, Entry>,
        left_out: &BTreeSet<String>,
    ) -> Result<()> {
        let sections = Self::ancestors(entries, |id| left_out.contains(id))?;
        // bounded: the same 512 navigation entries.
        let left_out: BTreeSet<String> = sections
            .into_iter()
            .filter(|id| {
                entries.get(id).is_some_and(|entry| entry.href.is_none())
            })
            .chain(left_out.iter().cloned())
            .collect();
        let ancestors = Self::ancestors(entries, |id| !left_out.contains(id))?;
        entries.retain(|id, entry| {
            if !left_out.contains(id) {
                return true;
            }
            if ancestors.contains(id) {
                entry.page = None;
                entry.href = None;
                return true;
            }
            false
        });
        Ok(())
    }

    /// The entries above those that `chosen` names.
    fn ancestors(
        entries: &BTreeMap<String, Entry>,
        chosen: impl Fn(&str) -> bool,
    ) -> Result<BTreeSet<String>> {
        let mut ancestors = BTreeSet::new(); // bounded: the same 512 navigation entries.
        for (_, entry) in entries.iter().filter(|(id, _)| chosen(id)) {
            let mut parent = entry.parent.as_ref();
            let mut depth = 0;
            while let Some(id) = parent {
                depth += 1;
                ensure!(depth <= 16, "navigation exceeds depth 16");
                if !ancestors.insert(id.clone()) {
                    break;
                }
                parent =
                    entries.get(id).and_then(|entry| entry.parent.as_ref());
            }
        }
        Ok(ancestors)
    }

    // A chapter selects its first authored descendant when it has no
    // overview page. The full tree remains available for current-section state.
    pub(super) fn destination(&self, id: &str) -> &Entry {
        let entry = &self.entries[id];
        if entry.href.is_some() {
            return entry;
        }
        self.destination(&self.children[&Some(id.to_owned())][0])
    }

    pub(super) fn tabs(
        &self,
        active: &str,
        section: &str,
        prefix: &str,
        additional: &str,
    ) -> String {
        let mut html = String::from("<ul>");
        if let Some(roots) = self.children.get(&None) {
            for id in roots {
                let entry = &self.entries[id];
                let destination = self.destination(id);
                html.push_str(&format!(
                    "<li><a href=\"{}\"{}{}>{}</a></li>",
                    esc(&destination
                        .href
                        .as_ref()
                        .expect("validated destination")
                        .href(prefix)),
                    if self.active(id, section) {
                        " class=\"active-section\""
                    } else {
                        ""
                    },
                    if destination.page.as_deref() == Some(active) {
                        " aria-current=\"page\""
                    } else if self.active(id, section) {
                        " aria-current=\"location\""
                    } else {
                        ""
                    },
                    esc(&entry.label),
                ));
            }
        }
        html.push_str(additional);
        html.push_str("</ul>");
        html
    }

    pub(super) fn active(&self, id: &str, page: &str) -> bool {
        self.entries[id].page.as_deref() == Some(page) ||
            self.children.get(&Some(id.into())).is_some_and(|children| {
                children.iter().any(|child| self.active(child, page))
            })
    }

    pub(super) fn html(
        &self,
        parent: Option<&str>,
        active: &str,
        prefix: &str,
    ) -> String {
        super::super::sidebar_tree::list(&self.items(parent, active, prefix))
    }

    fn items(
        &self,
        parent: Option<&str>,
        active: &str,
        prefix: &str,
    ) -> String {
        let mut html = String::new();
        if let Some(children) = self.children.get(&parent.map(str::to_owned)) {
            for id in children {
                let entry = &self.entries[id];
                let href = entry.href.as_ref().map(|href| href.href(prefix));
                let item = super::super::sidebar_tree::SidebarItem {
                    id,
                    href: href.as_deref(),
                    label: &entry.label,
                    current: (entry.page.as_deref() == Some(active)).into(),
                    hint: None,
                    note: None,
                };
                if self.children.contains_key(&Some(id.clone())) {
                    html.push_str(&item.branch(
                        self.active(id, active),
                        &self.items(Some(id), active, prefix),
                    ));
                } else {
                    html.push_str(&item.leaf());
                }
            }
        }
        html
    }
}
