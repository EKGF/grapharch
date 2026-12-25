//! The sidebar items that are the same on every page at the same depth.
use {
    anyhow::Result,
    std::{
        collections::HashMap,
        sync::{Arc, Mutex, PoisonError},
    },
};

/// Rendered items, with everything beneath them, that neither are nor lead
/// to the page showing the sidebar. Only the way back to the website root
/// differs between the pages that show one.
// bounded: the items of whole section trees, for each depth of a route.
#[derive(Default)]
pub(super) struct ClosedItems(
    Mutex<HashMap<String, HashMap<String, Arc<str>>>>,
);

impl ClosedItems {
    /// The item of the page `id` as pages with this `prefix` show it,
    /// rendered on first use.
    pub(super) fn get(
        &self,
        prefix: &str,
        id: &str,
        render: impl FnOnce() -> Result<String>,
    ) -> Result<Arc<str>> {
        if let Some(item) =
            self.items().get(prefix).and_then(|items| items.get(id))
        {
            return Ok(item.clone());
        }
        // Rendering an item asks for the items beneath it.
        let item: Arc<str> = render()?.into();
        self.items()
            .entry(prefix.to_owned())
            .or_default()
            .insert(id.to_owned(), item.clone());
        Ok(item)
    }

    fn items(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<String, HashMap<String, Arc<str>>>>
    {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
