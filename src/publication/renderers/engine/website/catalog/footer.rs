//! Footer guide selection is independent of software-project facts.
use super::Catalog;
impl Catalog {
    pub(in crate::publication::renderers::engine::website) fn footer_guides(
        &self,
    ) -> Vec<(String, String)> {
        // bounded: three selected guides and one candidate.
        let mut guides = Vec::new();
        for page in self.pages.values().filter(|page| {
            !self.chapters.contains(page.id.as_str()) &&
                !page.asset &&
                !page.hidden &&
                !page.route.is_empty() &&
                page.parent.is_none()
        }) {
            guides.push(page);
            guides
                .sort_by(|a, b| (a.order, &a.title).cmp(&(b.order, &b.title)));
            guides.truncate(3);
        }
        guides
            .into_iter()
            .map(|page| (page.title.clone(), page.route.clone()))
            .collect()
    }
}
