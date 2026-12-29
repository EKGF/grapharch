//! The lists that lead to the pages of things: all classes, the things of a
//! class, and the things that one name means.
use {
    super::{
        addresses::Clash,
        plan::{ClassPage, ThingPages},
    },
    grapharch_core::{limits::PAGE_CONTENT_BYTES, plain_text::PlainText},
    grapharch_documentor_support::object_pages::routes::relative,
    oxrdf::NamedNode,
};

/// The page that lists the classes.
pub(crate) const INDEX_ROUTE: &str = "data/things/";
/// Most things on one page of a class.
const PER_PAGE: usize = 1000;
/// Most Markdown of one list. The page has other content as well.
pub(crate) const LISTED_BYTES: usize = PAGE_CONTENT_BYTES / 4 * 3;

/// How many pages list `things` things.
pub(crate) fn list_pages(things: usize) -> usize {
    things.div_ceil(PER_PAGE).max(1)
}

/// One page of the list of a class.
pub(crate) struct ListPage {
    pub(crate) route: String,
    pub(crate) title: String,
    pub(crate) body:  String,
}

/// A link to the page at `route`, from the one at `from`.
pub(crate) fn link(title: &str, from: &str, route: &str) -> String {
    format!(
        "[{}]({})",
        PlainText::new(title).cell(),
        relative(from, &format!("{route}index.md"))
    )
}

impl ThingPages {
    /// The things at `places` by title, each as one line of a list. Things
    /// with the same title are told apart by their IRI.
    pub(crate) fn lines(&self, places: &[usize], from: &str) -> Vec<String> {
        let mut sorted: Vec<_> = places
            .iter()
            .map(|place| {
                let page = &self.things[*place];
                (
                    page.title.to_lowercase(),
                    &page.thing.main.iri,
                    page,
                )
            })
            .collect(); // bounded: `places`.
        sorted
            .sort_by(|left, right| (&left.0, left.1).cmp(&(&right.0, right.1)));
        let same = |left: usize, right: usize| {
            sorted
                .get(right)
                .is_some_and(|other| other.0 == sorted[left].0)
        };
        sorted
            .iter()
            .enumerate()
            .map(|(place, (_, iri, page))| {
                let link = link(&page.title, from, &page.route);
                if same(place, place + 1) || place > 0 && same(place, place - 1)
                {
                    format!("- {link}, `{}`\n", iri.as_str())
                } else {
                    format!("- {link}\n")
                }
            })
            .collect()
    }

    /// The table of all classes.
    pub(crate) fn index(&self) -> String {
        let mut classes: Vec<&ClassPage> = self.shown_classes().collect(); // bounded: the classes.
        classes.sort_by_cached_key(|class| {
            (
                class.title.to_lowercase(),
                class.class.iri.clone(),
            )
        });
        let mut body = String::from(
            "Everything that the RDF files describe, other than the terms of \
             vocabularies. Each thing has a page with what all files state \
             about it.\n\n| Class | Things |\n| --- | ---: |\n",
        );
        for (written, class) in classes.iter().enumerate() {
            if body.len() > LISTED_BYTES {
                body.push_str(&format!(
                    "\n{} more classes are not in this table. Each has a page \
                     in the navigation.\n",
                    classes.len() - written
                ));
                break;
            }
            body.push_str(&format!(
                "| {} | {} |\n",
                link(&class.title, INDEX_ROUTE, &class.route),
                self.listed(class).len()
            ));
        }
        body
    }

    /// The things with a page that are instances of `class`.
    fn listed(&self, class: &ClassPage) -> Vec<usize> {
        class
            .class
            .listed
            .iter()
            .copied()
            .filter(|place| self.classes[self.things[*place].class].shown)
            .collect() // bounded: the things of one class.
    }

    /// The pages that list the things of `class`; the first is the page of
    /// the class. `term` is the class as a link or a name.
    pub(crate) fn class_pages(
        &self,
        class: &ClassPage,
        term: &str,
    ) -> Vec<ListPage> {
        let listed = self.listed(class);
        let pages = list_pages(listed.len());
        let route = |page: usize| {
            if page == 0 {
                class.route.clone()
            } else {
                format!("{}-/{}/", class.route, page + 1)
            }
        };
        // Sorted over all pages; each page then has its own links.
        (0..pages)
            .map(|page| {
                let here = route(page);
                let mut body = format!(
                    "{} {} of the class {term}.\n",
                    listed.len(),
                    if listed.len() == 1 { "thing" } else { "things" }
                );
                if pages > 1 {
                    let numbers: Vec<String> = (0..pages)
                        .map(|other| {
                            if other == page {
                                format!("**{}**", other + 1)
                            } else {
                                link(
                                    &(other + 1).to_string(),
                                    &here,
                                    &route(other),
                                )
                            }
                        })
                        .collect(); // bounded: the pages of one class.
                    body.push_str(&format!("\nPage {}\n", numbers.join(" ")));
                }
                body.push('\n');
                for line in self
                    .lines(&listed, &here)
                    .iter()
                    .skip(page * PER_PAGE)
                    .take(PER_PAGE)
                {
                    body.push_str(line);
                }
                ListPage {
                    title: if page == 0 {
                        class.title.clone()
                    } else {
                        format!("{}, page {}", class.title, page + 1)
                    },
                    route: here,
                    body,
                }
            })
            .collect()
    }

    /// The page that tells the things of `clash` apart.
    pub(crate) fn things_named(&self, clash: &Clash) -> ListPage {
        Self::named(
            clash,
            "things",
            clash.of.iter().map(|place| {
                let page = &self.things[*place];
                (
                    page.title.as_str(),
                    &page.route,
                    &page.thing.main.iri,
                )
            }),
        )
    }

    /// The page that tells the classes of `clash` apart.
    pub(crate) fn classes_named(&self, clash: &Clash) -> ListPage {
        Self::named(
            clash,
            "classes",
            clash
                .of
                .iter()
                .map(|place| &self.classes[*place])
                .filter(|class| class.shown)
                .map(|class| {
                    (
                        class.title.as_str(),
                        &class.route,
                        &class.class.iri,
                    )
                }),
        )
    }

    fn named<'a>(
        clash: &Clash,
        kind: &str,
        meant: impl Iterator<Item = (&'a str, &'a String, &'a NamedNode)>,
    ) -> ListPage {
        let mut body = format!(
            "Several {kind} have this name. Each has a page at an address of \
             its own.\n\n"
        );
        let mut title = String::new();
        for (name, route, iri) in meant {
            if title.is_empty() {
                name.clone_into(&mut title);
            }
            if body.len() > LISTED_BYTES {
                body.push_str("\nMore are not in this list.\n");
                break;
            }
            body.push_str(&format!(
                "- {}, `{}`\n",
                link(name, &clash.route, route),
                iri.as_str()
            ));
        }
        ListPage { route: clash.route.clone(), title, body }
    }
}

#[cfg(test)]
mod tests {
    use super::super::plan::tests::harbour;

    #[test]
    fn the_things_of_a_large_class_are_on_several_pages() {
        let pages = harbour(2500, 20_000);
        let ships = &pages.classes[1];
        let lists = pages.class_pages(ships, "`Ship`");
        assert_eq!(lists.len(), 3);
        assert_eq!(lists[2].route, "ship/-/3/");
        assert!(
            lists[0]
                .body
                .starts_with("2500 things of the class `Ship`.")
        );
        assert!(lists[0].body.contains("**1** [2](-/2/index.md)"));
        assert!(lists[2].body.contains("[1](../../index.md)"));
        assert!(lists[2].body.contains("](../../ship02499/index.md)"));
        let listed: usize = lists
            .iter()
            .map(|list| list.body.matches("\n- ").count())
            .sum();
        assert_eq!(listed, 2500);
    }

    #[test]
    fn a_name_of_several_things_leads_to_each() {
        let pages = harbour(1, 100);
        let berths = &pages.classes[0];
        let page = pages.things_named(&berths.clashes[0]);
        assert_eq!(page.route, "berth/quay/");
        assert_eq!(page.title, "Quay");
        assert!(page.body.contains("https://harbour.example/a/Quay"));
        assert!(page.body.contains("https://harbour.example/b/Quay"));
    }
}
