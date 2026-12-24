//! The reading order of the Documentation pages. Every page shows it in its
//! sidebar, so it is worked out once for the website.
use {
    super::{Catalog, Page},
    oxrdf::NamedNode,
    std::collections::HashMap,
};

/// The pages below each page, and all of them in the order they are read.
#[derive(Default)]
pub(super) struct Order {
    // bounded: the catalog's pages, here and below.
    top:      Vec<String>,
    children: HashMap<String, Vec<String>>,
    reading:  Vec<String>,
    position: HashMap<String, usize>,
}

impl Order {
    fn of(catalog: &Catalog) -> Self {
        let mut pages: Vec<_> = catalog
            .pages
            .values()
            .filter(|page| {
                page.listed() && !catalog.chapters.contains(page.id.as_str())
            })
            .collect();
        pages.sort_by(|a, b| {
            (a.order, &a.title, &a.id).cmp(&(b.order, &b.title, &b.id))
        });
        let mut order = Self::default();
        for page in pages {
            let siblings = match &page.parent {
                Some(parent) => {
                    order.children.entry(parent.as_str().into()).or_default()
                },
                None => &mut order.top,
            };
            siblings.push(page.id.as_str().into());
        }
        // Depth first: a page comes before the pages below it.
        let mut open: Vec<_> = order.top.iter().rev().cloned().collect();
        while let Some(id) = open.pop() {
            if let Some(children) = order.children.get(&id) {
                open.extend(children.iter().rev().cloned());
            }
            order.position.insert(id.clone(), order.reading.len());
            order.reading.push(id);
        }
        order
    }
}

impl Catalog {
    /// The order of a catalog that is complete: pages are only written when
    /// nothing changes their places any more.
    fn order(&self) -> &Order { self.order.get_or_init(|| Order::of(self)) }

    /// The listed pages directly below `parent`, or those at the top.
    pub(super) fn ordered(&self, parent: Option<&NamedNode>) -> Vec<&Page> {
        let order = self.order();
        parent
            .map_or(Some(&order.top), |id| {
                order.children.get(id.as_str())
            })
            .into_iter()
            .flatten()
            .map(|id| &self.pages[id])
            .collect()
    }

    /// The pages read before and after `id`.
    pub(super) fn neighbours(&self, id: &NamedNode) -> [Option<&Page>; 2] {
        let order = self.order();
        let Some(index) = order.position.get(id.as_str()) else {
            return [None, None];
        };
        [index.checked_sub(1), Some(index + 1)].map(|index| {
            index
                .and_then(|index| order.reading.get(index))
                .map(|id| &self.pages[id])
        })
    }
}
