//! A code reference with more items than pages. Nothing is left out for want
//! of a page: declarations move to the page of their module, and when the
//! modules alone are too many, the most deeply nested ones move to the page
//! of the module that encloses them.
use {
    super::{Index, Node},
    grapharch_core::diagnostics::{Diagnostic, Severity},
    std::collections::BTreeMap,
};

/// Where the items of a reference are documented.
struct Arrangement {
    /// The depth of each module, 1 for the root of a package.
    // bounded: OBSERVATIONS modules.
    depths: BTreeMap<String, usize>,
    /// Modules nested deeper than this share the page of an enclosing one.
    deepest: usize,
}

impl Arrangement {
    fn of(nodes: &BTreeMap<String, Node>, pages: usize) -> Self {
        let mut depths = BTreeMap::new();
        for (route, _) in nodes.iter().filter(|(_, node)| node.module) {
            // bounded: the module nesting the collectors accept.
            let mut path = vec![route.as_str()];
            let known = loop {
                let last = path[path.len() - 1];
                if let Some(depth) = depths.get(last) {
                    path.pop();
                    break *depth;
                }
                match nodes[last].parent.as_deref() {
                    Some(parent) if nodes.contains_key(parent) => {
                        path.push(parent)
                    },
                    _ => break 0,
                }
            };
            for (above, route) in path.into_iter().rev().enumerate() {
                depths.insert(route.to_owned(), known + above + 1);
            }
        }
        let mut counts = BTreeMap::<usize, usize>::new(); // bounded: module depths.
        for depth in depths.values() {
            *counts.entry(*depth).or_default() += 1;
        }
        let mut total = 0;
        let deepest = counts
            .into_iter()
            .take_while(|(depth, count)| {
                total += count;
                total <= pages || *depth == 1
            })
            .last()
            .map_or(1, |(depth, _)| depth);
        Self { depths, deepest }
    }

    fn has_page(&self, route: &str) -> bool {
        self.depths
            .get(route)
            .is_some_and(|depth| *depth <= self.deepest)
    }

    fn folds_modules(&self) -> bool {
        self.depths.values().any(|depth| *depth > self.deepest)
    }
}

impl Index {
    /// Leave at most `pages` pages, or one for every package if there are
    /// more of those, with every item documented on one of them.
    pub(super) fn fold(&mut self, pages: usize) {
        let items = self.nodes.len();
        if items <= pages {
            return
        }
        let arrangement = Arrangement::of(&self.nodes, pages);
        // bounded: OBSERVATIONS items and OBSERVED_BYTES, moved not copied.
        let mut kept = BTreeMap::new();
        let mut folded = Vec::new();
        let mut parents = BTreeMap::new();
        for (route, node) in std::mem::take(&mut self.nodes) {
            if arrangement.has_page(&route) {
                kept.insert(route, node);
            } else {
                parents.insert(route, node.parent.clone());
                folded.push(node);
            }
        }
        for node in folded {
            let mut host = node.parent.clone();
            while let Some(route) =
                host.as_ref().filter(|route| !kept.contains_key(*route))
            {
                host = parents.get(route).cloned().flatten();
            }
            let Some(page) = host.and_then(|host| kept.get_mut(&host)) else {
                continue
            };
            page.folded.push(node);
        }
        for page in kept.values_mut() {
            // A module precedes what it contains, as its name begins theirs.
            page.folded
                .sort_by(|a, b| (&a.name, &a.kind).cmp(&(&b.name, &b.kind)));
        }
        self.nodes = kept;
        self.children.retain(|parent, _| {
            parent == super::MODULES || self.nodes.contains_key(parent)
        });
        for children in self.children.values_mut() {
            children.retain(|child| self.nodes.contains_key(child));
        }
        let modules = if arrangement.folds_modules() {
            format!(
                "; so are modules nested more than {} deep, on the page of \
                 the module around them",
                arrangement.deepest
            )
        } else {
            String::new()
        };
        self.report(Diagnostic::new(
            Severity::Info,
            "code-reference-condensed",
            format!(
                "The code reference has {items} items, more than the {pages} \
                 pages it may have. Declarations are documented on the page \
                 of their module{modules}."
            ),
            super::MODULES,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A package of three modules, one within another, each with two
    /// functions.
    fn harbour() -> Index {
        let mut index = Index::default();
        let mut parent = super::super::MODULES.to_owned();
        let mut name = String::from("harbour");
        for level in ["", "::quay", "::berth"] {
            name.push_str(level);
            let route = format!("code/{}/", name.replace("::", "/"));
            index
                .insert(Node {
                    route: route.clone(),
                    name: name.clone(),
                    kind: "module".into(),
                    language: "Rust".into(),
                    module: true,
                    parent: Some(parent),
                    ..Node::default()
                })
                .unwrap();
            for function in ["moor", "sail"] {
                index
                    .insert(Node {
                        route: format!("{route}fn-{function}/"),
                        name: format!("{name}::{function}"),
                        kind: "function".into(),
                        language: "Rust".into(),
                        parent: Some(route.clone()),
                        ..Node::default()
                    })
                    .unwrap();
            }
            parent = route;
        }
        index
    }

    fn folded<'a>(index: &'a Index, page: &str) -> Vec<&'a str> {
        index.nodes[page]
            .folded
            .iter()
            .map(|node| node.name.as_str())
            .collect()
    }

    #[test]
    fn a_reference_within_its_pages_keeps_one_page_per_item() {
        let mut index = harbour();
        index.fold(9);
        assert_eq!(index.nodes.len(), 9);
        assert!(index.issues.is_empty());
    }

    #[test]
    fn declarations_move_to_the_page_of_their_module() {
        let mut index = harbour();
        index.fold(8);
        assert_eq!(index.nodes.len(), 3);
        assert_eq!(folded(&index, "code/harbour/quay/"), [
            "harbour::quay::moor",
            "harbour::quay::sail"
        ]);
        assert_eq!(index.issues.len(), 1);
    }

    #[test]
    fn deep_modules_move_to_the_page_around_them() {
        let mut index = harbour();
        index.fold(2);
        assert_eq!(index.nodes.len(), 2);
        assert_eq!(folded(&index, "code/harbour/quay/"), [
            "harbour::quay::berth",
            "harbour::quay::berth::moor",
            "harbour::quay::berth::sail",
            "harbour::quay::moor",
            "harbour::quay::sail",
        ]);
        assert!(index.issues[0].message.contains("more than 2 deep"));
        assert!(index.children["code/harbour/quay/"].is_empty());
    }
}
