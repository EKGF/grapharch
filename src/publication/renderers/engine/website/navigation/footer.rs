//! A footer navigation renders as columns: each top-level entry heads one
//! column that lists its descendants in reading order.
use super::{
    super::super::markup::html_escape as esc,
    entry::Entry,
    navigations::Navigations,
    region::NavigationRegion,
    tree::Tree,
};

impl Navigations {
    /// The authored footer columns, to place in a footer grid, when the
    /// profile declares a footer navigation.
    pub(in crate::publication::renderers::engine::website) fn footer_columns(
        &self,
        prefix: &str,
    ) -> Option<String> {
        self.trees
            .get(&NavigationRegion::Footer)
            .map(|tree| tree.footer_columns(prefix))
    }
}

impl Tree {
    pub(super) fn footer_columns(&self, prefix: &str) -> String {
        let mut html = String::new();
        for root in self.children.get(&None).into_iter().flatten() {
            let entry = &self.entries[root];
            let mut links = String::new();
            self.footer_links(root, prefix, &mut links);
            let heading = if links.is_empty() {
                // A top-level link without descendants is a column of one.
                links = Self::footer_link(entry, prefix);
                String::new()
            } else {
                format!("<h2>{}</h2>", Self::footer_link(entry, prefix))
            };
            html.push_str(&format!(
                "<nav class=\"footer-navigation-column\" \
                 aria-label=\"{}\">{heading}{links}</nav>",
                esc(&entry.label)
            ));
        }
        html
    }

    fn footer_links(&self, parent: &str, prefix: &str, html: &mut String) {
        for id in self
            .children
            .get(&Some(parent.to_owned()))
            .into_iter()
            .flatten()
        {
            html.push_str(&Self::footer_link(&self.entries[id], prefix));
            self.footer_links(id, prefix, html);
        }
    }

    fn footer_link(entry: &Entry, prefix: &str) -> String {
        match &entry.href {
            Some(href) => {
                format!(
                    "<a href=\"{}\">{}</a>",
                    esc(&href.href(prefix)),
                    esc(&entry.label)
                )
            },
            None => format!("<span>{}</span>", esc(&entry.label)),
        }
    }
}
