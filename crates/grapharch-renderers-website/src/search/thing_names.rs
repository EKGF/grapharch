//! What search finds the page of a thing by when its text has no room.
use {
    crate::catalog::{Catalog, Page, ThingRole},
    std::collections::HashMap,
};

/// The identifiers of the things that have a page.
pub(super) struct ThingNames<'a>(
    // bounded: the subjects that links lead to.
    HashMap<&'a str, Vec<&'a str>>,
);

impl<'a> ThingNames<'a> {
    pub(super) fn of(catalog: &'a Catalog) -> Self {
        // bounded: `Self`.
        let mut names: HashMap<&str, Vec<&str>> = catalog
            .pages
            .iter()
            .filter(|(_, page)| page.thing_role == Some(ThingRole::Thing))
            .map(|(id, _)| (id.as_str(), Vec::new()))
            .collect();
        for (subject, (page, _)) in &catalog.subjects {
            if let Some(names) = names.get_mut(page.as_str()) {
                names.push(subject);
            }
        }
        for names in names.values_mut() {
            names.sort_unstable();
        }
        Self(names)
    }

    /// Whether no thing has a page.
    pub(super) fn is_empty(&self) -> bool { self.0.is_empty() }

    /// The class of the thing that `page` is about, and its identifiers.
    pub(super) fn about(&self, catalog: &Catalog, page: &Page) -> String {
        let class = page
            .parent
            .as_ref()
            .and_then(|class| catalog.pages.get(class.as_str()))
            .map(|class| class.title.as_str());
        let names = self.0.get(page.id.as_str()).into_iter().flatten().copied();
        // bounded: the names of one thing.
        class.into_iter().chain(names).collect::<Vec<_>>().join(" ")
    }
}
