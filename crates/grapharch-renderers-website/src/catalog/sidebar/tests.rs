use {
    super::{Order, Page, Sidebar, TOP_PAGES, Tree},
    crate::sidebar_limits::MAX_WHOLE_TREE,
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque},
};

/// A Documentation chapter: its pages by identity.
struct Harbour(BTreeMap<String, Page>);

impl Harbour {
    fn new() -> Self { Self(BTreeMap::new()) }

    fn page(&mut self, name: &str, parent: Option<&str>) {
        let id = |name: &str| NamedNode::new_unchecked(format!("urn:{name}"));
        self.0.insert(format!("urn:{name}"), Page {
            id:               id(name),
            title:            name.to_owned(),
            navigation_label: name.to_owned(),
            source:           format!("{name}.md"),
            route:            format!("{name}.html"),
            asset:            false,
            binary:           false,
            hidden:           false,
            noindex:          false,
            order:            500,
            parent:           parent.map(id),
            parent_title:     None,
            thing_role:       None,
            headings:         HashSet::new(),
            size:             Default::default(),
        });
    }

    /// `folders` folders with an index page, over `each` pages.
    fn folders(folders: usize, each: usize) -> Self {
        let mut harbour = Self::new();
        for folder in 0..folders {
            let folder = format!("area-{folder}");
            harbour.page(&folder, None);
            for quay in 0..each {
                harbour.page(&format!("{folder}-quay-{quay}"), Some(&folder));
            }
        }
        harbour
    }

    fn flat(pages: usize) -> Self {
        let mut harbour = Self::new();
        for quay in 0..pages {
            harbour.page(&format!("quay-{quay}"), None);
        }
        harbour
    }

    fn order(&self) -> Order { Order::sorted(self.0.values().collect()) }

    /// Everything the page `name` shows that leads to other pages, except
    /// its own text.
    fn shown(&self, order: &Order, name: &str, grouped: bool) -> String {
        let tree = Tree { pages: &self.0, order };
        let id = format!("urn:{name}");
        let mut open = HashSet::new();
        let mut cursor = self.0.get(&id);
        while let Some(page) = cursor {
            open.insert(page.id.as_str().to_owned());
            cursor = page
                .parent
                .as_ref()
                .and_then(|parent| self.0.get(parent.as_str()));
        }
        let active = NamedNode::new_unchecked(&id);
        let sidebar = Sidebar { tree, active: &active, open, prefix: "" };
        let navigation = if grouped {
            sidebar.grouped()
        } else {
            sidebar.items(None)
        };
        let parent = self.0.contains_key(&id).then_some(id.as_str());
        let listing = if parent.is_some() || name == TOP_PAGES.slug {
            tree.listing(parent, "").unwrap_or_default()
        } else {
            String::new()
        };
        navigation + &listing
    }

    /// The pages that following links from `start` leads to.
    fn reached(&self, start: &str, grouped: bool) -> BTreeSet<String> {
        let order = self.order();
        let mut reached = BTreeSet::from([start.to_owned()]);
        let mut open = VecDeque::from([start.to_owned()]);
        while let Some(name) = open.pop_front() {
            for link in self
                .shown(&order, &name, grouped)
                .split("href=\"")
                .skip(1)
                .filter_map(|rest| rest.split_once(".html"))
                .map(|(name, _)| name.to_owned())
            {
                if reached.insert(link.clone()) {
                    open.push_back(link);
                }
            }
        }
        reached
    }
}

fn links(html: &str) -> usize { html.matches("href=\"").count() }

#[test]
fn a_page_shows_the_whole_tree_up_to_the_limit() {
    // One folder of 256 pages, and one page more than that at the top.
    let mut harbour = Harbour::folders(1, 255);
    while harbour.0.len() < MAX_WHOLE_TREE {
        harbour.page(&format!("quay-{}", harbour.0.len()), None);
    }
    for grouped in [true, false] {
        let order = harbour.order();
        let shown = harbour.shown(&order, "quay-300", grouped);
        assert_eq!(links(&shown), MAX_WHOLE_TREE);
        assert!(!shown.contains("directly beneath"));
    }
    harbour.page("quay-more", None);
    for grouped in [true, false] {
        let order = harbour.order();
        let shown = harbour.shown(&order, "quay-300", grouped);
        // The folder is a link, and the link to all takes one place more.
        assert_eq!(links(&shown), 101);
        assert!(shown.contains("All 258"));
        assert!(shown.contains("aria-current=\"page\""));
    }
}

#[test]
fn a_large_website_shows_the_way_to_the_page_and_its_neighbours() {
    let harbour = Harbour::folders(20, 40);
    let order = harbour.order();
    for grouped in [true, false] {
        let shown = harbour.shown(&order, "area-7-quay-3", grouped);
        // Twenty folders and the forty pages of one of them.
        assert_eq!(links(&shown), 60);
        assert!(shown.contains("href=\"area-7-quay-39.html\""));
        assert!(!shown.contains("href=\"area-8-quay-0.html\""));
        assert!(shown.contains("title=\"40 directly beneath\""));
    }
}

#[test]
fn every_page_of_a_large_website_is_reached_by_links() {
    let mut mixed = Harbour::folders(3, 400);
    for quay in 0..300 {
        mixed.page(&format!("deep-{quay}"), Some("area-1-quay-350"));
    }
    for (harbour, start) in [
        (Harbour::folders(40, 20), "area-0"),
        (Harbour::flat(700), "quay-0"),
        (mixed, "area-0"),
    ] {
        for grouped in [true, false] {
            let reached = harbour.reached(start, grouped);
            for page in harbour.0.values() {
                assert!(
                    reached.contains(&page.title),
                    "{} is not reached",
                    page.title
                );
            }
        }
    }
}

#[test]
fn the_sidebar_of_a_large_website_does_not_grow_with_it() {
    let sizes: Vec<usize> = [600, 1200, 2400]
        .into_iter()
        .map(|pages| {
            let harbour = Harbour::flat(pages);
            links(&harbour.shown(&harbour.order(), "quay-5", true))
        })
        .collect();
    assert_eq!(sizes, [101, 101, 101]);
}
