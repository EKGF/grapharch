//! The list of things on the page of a file that describes them.
use {
    super::{
        lists::{INDEX_ROUTE, LISTED_BYTES, link},
        plan::ThingPages,
    },
    grapharch_core::{dataset::identity, limits::FRAGMENT_BYTES},
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// Most Markdown of one part of a list.
const PART_BYTES: usize = FRAGMENT_BYTES / 4 * 3;

/// The list of the things that one file describes.
#[derive(Clone, Debug, Default)]
pub struct FileList {
    /// The Markdown, in parts that each fit one fragment.
    // bounded: LISTED_BYTES.
    pub parts: Vec<String>,
    /// How many of the file's instances the listed things are.
    pub instances: usize,
}

impl FileList {
    /// The revision of a page that shows this list of the things of a file
    /// at `snapshot`: things can lose their pages after it was written.
    pub fn revision(&self, snapshot: &NamedNode) -> NamedNode {
        let content: Vec<&str> = std::iter::once(snapshot.as_str())
            .chain(self.parts.iter().map(String::as_str))
            .collect(); // bounded: `self`.
        identity("things-of-file-revision", &content)
    }
}

impl ThingPages {
    /// The list of the things that `instances` name, for the page of their
    /// file at `from`. Instances of one thing are listed once.
    pub fn list<'a>(
        &self,
        instances: impl Iterator<Item = &'a NamedNode>,
        from: &str,
    ) -> Option<FileList> {
        let mut named = 0;
        // bounded: the things of one file, by the place of their class.
        let mut classes: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for place in instances.filter_map(|iri| self.place_of(iri)) {
            named += 1;
            classes
                .entry(self.things[place].class)
                .or_default()
                .insert(place);
        }
        let things: usize = classes.values().map(BTreeSet::len).sum();
        if things == 0 {
            return None;
        }
        let mut list = Parts::new(match (things, named - things) {
            (1, 0) => {
                "This has a page of its own, with what all files state about \
                 it.\n"
                    .to_owned()
            },
            (_, 0) => {
                "Each of these has a page of its own, with what all files \
                 state about it.\n"
                    .to_owned()
            },
            (things, names) => {
                format!(
                    "These are {things} {}, because {names} of them {} \
                     another name of a listed thing. Each thing has a page of \
                     its own, with what all files state about it.\n",
                    if things == 1 { "thing" } else { "things" },
                    if names == 1 { "is" } else { "are" }
                )
            },
        });
        let mut written = 0;
        'classes: for (class, places) in &classes {
            let class = &self.classes[*class];
            // bounded: the things of one file.
            let places: Vec<usize> = places.iter().copied().collect();
            let mut heading = Some(format!(
                "\n**{}**\n\n",
                link(&class.title, from, &class.route)
            ));
            for line in self.lines(&places, from) {
                let line = heading.take().unwrap_or_default() + &line;
                if !list.add(&line) {
                    break 'classes;
                }
                written += 1;
            }
        }
        if written < things {
            list.end(&format!(
                "\n{} more things of this file are not in this list. {} has \
                 every thing by its class.\n",
                things - written,
                link("Things", from, INDEX_ROUTE)
            ));
        }
        Some(FileList { parts: list.0, instances: named })
    }
}

/// The parts of a list, each of which fits one fragment.
struct Parts(Vec<String>); // bounded: LISTED_BYTES.

impl Parts {
    fn new(opening: String) -> Self { Self(vec![opening]) }

    /// Add `line`, unless the list is as long as it can be.
    fn add(&mut self, line: &str) -> bool {
        let bytes: usize = self.0.iter().map(String::len).sum();
        if bytes + line.len() > LISTED_BYTES {
            return false;
        }
        let last = self.0.last_mut().expect("a list has an opening");
        if last.len() + line.len() > PART_BYTES {
            self.0.push(line.to_owned());
        } else {
            last.push_str(line);
        }
        true
    }

    fn end(&mut self, note: &str) {
        self.0
            .last_mut()
            .expect("a list has an opening")
            .push_str(note);
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{
            super::plan::tests::{harbour, iri},
            *,
        },
        grapharch_core::limits::PAGE_CONTENT_BYTES,
    };

    #[test]
    fn a_file_lists_each_thing_once_beneath_its_class() {
        let pages = harbour(2, 100);
        let names = ["ship00000", "vessel", "a/Quay", "b/Quay", "gone"];
        let iris: Vec<_> = names.iter().map(|name| iri(name)).collect();
        let list = pages
            .list(iris.iter(), "data/datasets/harbour.ttl/")
            .expect("the file has things");
        assert_eq!(list.instances, 4);
        let [text] = list.parts.as_slice() else {
            panic!("{:?}", list.parts)
        };
        assert!(text.starts_with("These are 3 things, because 1 of them is"));
        assert!(
            text.contains(
                "**[Ship](../../../ship/index.md)**\n\n- \
                 [ship00000](../../../ship/ship00000/index.md)\n"
            ),
            "{text}"
        );
        // Two things with one title are told apart.
        assert!(
            text.contains("`https://harbour.example/a/Quay`"),
            "{text}"
        );
        assert!(pages.list([&iri("gone")].into_iter(), "x/").is_none());
    }

    #[test]
    fn a_list_that_is_too_long_counts_the_rest() {
        // More lines, each of at least 45 bytes, than the list has room for.
        let ships = LISTED_BYTES / 45 + 1000;
        let pages = harbour(ships, 2 * ships);
        let iris: Vec<_> = (0..ships)
            .map(|ship| iri(&format!("ship{ship:05}")))
            .collect();
        let list = pages.list(iris.iter(), "data/datasets/a.ttl/").unwrap();
        assert!(list.parts.len() > 1);
        assert!(list.parts.iter().all(|part| part.len() <= FRAGMENT_BYTES));
        let text = list.parts.concat();
        assert!(text.len() < PAGE_CONTENT_BYTES);
        let listed = text.matches("\n- ").count();
        assert!(listed > 5000 && listed < ships, "{listed}");
        assert!(
            text.contains(&format!("{} more things", ships - listed)),
            "{}",
            &text[text.len() - 200..]
        );
        assert!(text.contains("(../../things/index.md)"));
    }
}
