//! The pages that one website holds. Pages beyond that are left out and
//! reported; the rest of the website is published.
use {
    grapharch_core::{
        AUTHORED_MAX_PAGES,
        WEBSITE_MAX_PAGES,
        site_issue::SiteIssue,
    },
    std::path::Path,
};

/// How many pages have a place, and how many found none.
pub(super) struct PageRoom {
    /// Most authored pages, and most pages of any kind.
    authored:      usize,
    total:         usize,
    /// Places only pages of the root folder may take, such as the home page.
    reserved:      usize,
    used_authored: usize,
    used:          usize,
    omitted:       usize,
    /// The first page that was left out.
    first:         Option<String>,
}

impl PageRoom {
    pub(super) fn new() -> Self {
        Self::of(AUTHORED_MAX_PAGES, WEBSITE_MAX_PAGES, 256)
    }

    pub(super) fn of(authored: usize, total: usize, reserved: usize) -> Self {
        Self {
            authored,
            total,
            reserved,
            used_authored: 0,
            used: 0,
            omitted: 0,
            first: None,
        }
    }

    /// The order of the page at `path`, or none when there is no room.
    pub(super) fn admit(&mut self, path: &str, authored: bool) -> Option<u32> {
        let reserved = if Path::new(path)
            .parent()
            .is_some_and(|up| up.as_os_str() != "")
        {
            self.reserved
        } else {
            0
        };
        if self.used + reserved >= self.total ||
            (authored && self.used_authored + reserved >= self.authored)
        {
            self.omitted += 1;
            self.first.get_or_insert_with(|| path.to_owned());
            return None;
        }
        self.used += 1;
        self.used_authored += usize::from(authored);
        u32::try_from(self.used).ok()
    }

    /// The pages that were left out, as one quality issue.
    pub(super) fn issue(self) -> Option<SiteIssue> {
        Some(SiteIssue::OmittedPages {
            published: self.used,
            omitted:   self.omitted,
            first:     self.first?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::PageRoom;

    #[test]
    fn pages_beyond_the_room_are_counted_and_the_root_keeps_its_places() {
        let mut room = PageRoom::of(3, 10, 1);
        assert_eq!(room.admit("a/one.md", true), Some(1));
        assert_eq!(room.admit("a/two.md", true), Some(2));
        assert_eq!(room.admit("b/three.md", true), None);
        assert_eq!(room.admit("b/four.md", true), None);
        assert_eq!(room.admit("index.md", true), Some(3));
        assert_eq!(room.admit("data/index.md", false), Some(4));
        let issue = room.issue().unwrap().to_string();
        assert!(issue.contains("b/three.md"), "{issue}");
        assert!(issue.contains("2 pages"), "{issue}");
    }

    #[test]
    fn a_website_with_room_has_no_issue() {
        let mut room = PageRoom::new();
        assert_eq!(room.admit("docs/quay.md", true), Some(1));
        assert!(room.issue().is_none());
    }
}
