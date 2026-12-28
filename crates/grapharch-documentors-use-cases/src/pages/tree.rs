//! The part of the use case tree around one use case: the chain of its
//! ancestors, its siblings, and two levels beneath it.
use {
    super::{
        kind::Part,
        model::{Model, UseCase},
        text::cell,
    },
    anyhow::Result,
    grapharch_core::content_blocks::Boundary,
    grapharch_documentor_support::object_pages::{
        kind::ObjectPart,
        routes::relative,
    },
    oxrdf::NamedNode,
};

/// Most use cases shown beneath one parent, the current one included.
const MAX_SIBLINGS: usize = 12;
const MAX_CHILDREN: usize = 10;
/// Most use cases shown on the last level, over all children.
const MAX_LAST_LEVEL: usize = 30;
/// Most ancestors shown; the middle of a longer chain is counted.
const MAX_ANCESTORS: usize = 6;

/// One line of the tree.
#[derive(Debug, PartialEq, Eq)]
enum Node<'a> {
    Case {
        iri:      &'a NamedNode,
        children: Vec<Node<'a>>,
    },
    Current {
        children: Vec<Node<'a>>,
    },
    /// Use cases that are not shown, on the page that lists them all.
    More {
        count:    usize,
        of:       &'a NamedNode,
        children: Vec<Node<'a>>,
    },
}

/// The tree around one use case.
pub(super) struct Neighborhood<'a> {
    model: &'a Model,
    case:  &'a UseCase,
    root:  Node<'a>,
}

/// The indexes shown of `count` items when at most `limit` fit: the first
/// ones, and `kept` in place of the last of them when it would be hidden.
fn window(count: usize, limit: usize, kept: Option<usize>) -> Vec<usize> {
    let mut shown: Vec<usize> = (0..count.min(limit)).collect(); // bounded: `limit`.
    if let Some(kept) = kept.filter(|kept| *kept >= limit) {
        shown.pop();
        shown.push(kept);
    }
    shown
}

impl<'a> Neighborhood<'a> {
    pub(super) fn new(model: &'a Model, case: &'a UseCase) -> Self {
        let mut node = Node::Current { children: Self::beneath(model, case) };
        let ancestors = model.ancestors(case);
        if let Some(parent) = ancestors.last() {
            let position = parent
                .children
                .iter()
                .position(|iri| iri == &case.object.iri);
            let shown = window(parent.children.len(), MAX_SIBLINGS, position);
            let mut current = Some(node);
            let mut children: Vec<Node<'a>> = shown
                .iter()
                .filter_map(|index| {
                    if Some(*index) == position {
                        current.take()
                    } else {
                        Some(Node::Case {
                            iri:      &parent.children[*index],
                            children: Vec::new(),
                        })
                    }
                })
                .collect(); // bounded: MAX_SIBLINGS.
            Self::rest(&mut children, parent, shown.len());
            node = Node::Case { iri: &parent.object.iri, children };
            let above = &ancestors[..ancestors.len() - 1];
            let hidden = (above.len() + 1).saturating_sub(MAX_ANCESTORS);
            for (depth, ancestor) in above.iter().enumerate().rev() {
                // The root and the nearest ancestors stay.
                if hidden > 0 && (1..=hidden).contains(&depth) {
                    if depth == hidden {
                        node = Node::More {
                            count:    hidden,
                            of:       &case.object.iri,
                            children: vec![node],
                        };
                    }
                    continue;
                }
                node = Node::Case {
                    iri:      &ancestor.object.iri,
                    children: vec![node],
                };
            }
        }
        Self { model, case, root: node }
    }

    /// Two levels beneath the use case.
    fn beneath(model: &'a Model, case: &'a UseCase) -> Vec<Node<'a>> {
        let shown = case.children.len().min(MAX_CHILDREN);
        let each = MAX_LAST_LEVEL
            .checked_div(shown)
            .unwrap_or_default()
            .clamp(2, 6);
        let mut children: Vec<Node<'a>> = case.children[..shown]
            .iter()
            .filter_map(|iri| model.cases.get(iri))
            .map(|child| {
                let shown = child.children.len().min(each);
                let mut last: Vec<Node<'a>> = child.children[..shown]
                    .iter()
                    .map(|iri| Node::Case { iri, children: Vec::new() })
                    .collect(); // bounded: `each`.
                Self::rest(&mut last, child, shown);
                Node::Case { iri: &child.object.iri, children: last }
            })
            .collect(); // bounded: MAX_CHILDREN.
        Self::rest(&mut children, case, shown);
        children
    }

    fn rest(nodes: &mut Vec<Node<'a>>, parent: &'a UseCase, shown: usize) {
        let count = parent.children.len() - shown;
        if count > 0 {
            nodes.push(Node::More {
                count,
                of: &parent.object.iri,
                children: Vec::new(),
            });
        }
    }

    /// Whether there is anything to show but the use case itself.
    pub(super) fn is_empty(&self) -> bool {
        matches!(&self.root, Node::Current { children } if children.is_empty())
    }

    /// The tree as nested lists of links, for the use case's overview page.
    /// `apart` says whether each part of a use case has a page of its own.
    pub(super) fn markdown(&self, apart: bool) -> Result<String> {
        let mut body = Boundary::Tree {
            label: format!(
                "{} in the tree of use cases",
                self.case.object.title.chars().take(400).collect::<String>()
            ),
        }
        .markdown()?;
        self.write(&self.root, 0, apart, &mut body);
        body.push_str(&Boundary::End.markdown()?);
        Ok(body)
    }

    fn write(
        &self,
        node: &Node<'_>,
        depth: usize,
        apart: bool,
        body: &mut String,
    ) {
        let link = |iri: &NamedNode, part: Part| {
            self.model.cases.get(iri).map_or_else(String::new, |case| {
                let (page, section) = if apart || part == Part::Overview {
                    (part.beneath(&case.object.route), "")
                } else {
                    (case.object.route.clone(), "#ownership")
                };
                relative(
                    &self.case.object.route,
                    &format!("{page}index.md"),
                ) + section
            })
        };
        let title = |iri: &NamedNode| {
            self.model
                .cases
                .get(iri)
                .map_or_else(String::new, |case| cell(&case.object.title))
        };
        let (line, children) = match node {
            Node::Case { iri, children } => {
                (
                    format!("[{}]({})", title(iri), link(iri, Part::Overview)),
                    children,
                )
            },
            Node::Current { children } => {
                (
                    format!("**{}**", cell(&self.case.object.title)),
                    children,
                )
            },
            Node::More { count, of, children } => {
                (
                    format!("[+{count} more]({})", link(of, Part::Ownership)),
                    children,
                )
            },
        };
        body.push_str(&"    ".repeat(depth));
        body.push_str("- ");
        body.push_str(&line);
        body.push('\n');
        for child in children {
            self.write(child, depth + 1, apart, body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{kind::Kind, object::Object},
        *,
    };

    /// A model of `(name, parent)` use cases, in title order.
    fn model(cases: &[(&str, Option<&str>)]) -> Model {
        let iri = |name: &str| NamedNode::new_unchecked(format!("urn:{name}"));
        let mut model = Model::default();
        for (name, parent) in cases {
            model.cases.insert(iri(name), UseCase {
                object:   Object {
                    kind:  Kind::UseCase,
                    iri:   iri(name),
                    title: (*name).to_owned(),
                    badge: None,
                    route: format!("uc/area/{name}/"),
                    home:  None,
                },
                parent:   parent.map(iri),
                also_in:  Vec::new(),
                children: cases
                    .iter()
                    .filter(|(_, parent)| *parent == Some(*name))
                    .map(|(child, _)| iri(child))
                    .collect(),
                also_has: Vec::new(),
                stories:  Vec::new(),
            });
        }
        model
    }

    /// The lines of the tree around `name`, without the boundaries.
    fn lines(model: &Model, name: &str) -> Vec<String> {
        let case =
            &model.cases[&NamedNode::new_unchecked(format!("urn:{name}"))];
        Neighborhood::new(model, case)
            .markdown(true)
            .unwrap()
            .lines()
            .filter(|line| line.trim_start().starts_with("- "))
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn ancestors_siblings_and_two_levels_beneath_are_shown() {
        let model = model(&[
            ("harbour", None),
            ("berths", Some("harbour")),
            ("customs", Some("harbour")),
            ("planning", Some("berths")),
            ("repair", Some("berths")),
            ("tides", Some("planning")),
            ("moon", Some("tides")),
            ("stars", Some("moon")),
        ]);
        assert_eq!(lines(&model, "planning"), [
            "- [harbour](../harbour/index.md)",
            "    - [berths](../berths/index.md)",
            "        - **planning**",
            "            - [tides](../tides/index.md)",
            "                - [moon](../moon/index.md)",
            "        - [repair](../repair/index.md)",
        ]);
        // A leaf that is an only child.
        assert_eq!(lines(&model, "stars"), [
            "- [harbour](../harbour/index.md)",
            "    - [berths](../berths/index.md)",
            "        - [planning](../planning/index.md)",
            "            - [tides](../tides/index.md)",
            "                - [moon](../moon/index.md)",
            "                    - **stars**",
        ]);
        // A root shows no siblings: nothing holds them together.
        assert_eq!(lines(&model, "harbour")[0], "- **harbour**");
    }

    #[test]
    fn a_use_case_alone_has_no_tree() {
        let model = model(&[("harbour", None), ("yard", None)]);
        let case = model.cases.values().next().unwrap();
        assert!(Neighborhood::new(&model, case).is_empty());
    }

    #[test]
    fn many_siblings_and_children_are_counted_never_dropped() {
        let names: Vec<String> =
            (0..40).map(|index| format!("berth-{index:02}")).collect();
        let mut cases = vec![("harbour", None)];
        cases.extend(names.iter().map(|name| (name.as_str(), Some("harbour"))));
        let model = model(&cases);
        let around = lines(&model, "berth-33");
        assert_eq!(around.len(), 1 + MAX_SIBLINGS + 1, "{around:#?}");
        assert!(around.contains(&"    - **berth-33**".to_owned()));
        assert_eq!(
            around.last().unwrap(),
            "    - [+28 more](../harbour/-/ownership/index.md)"
        );
        assert_eq!(around, lines(&model, "berth-33"));
        // Without room for a page for each part, it is a section.
        let case = model
            .cases
            .values()
            .find(|case| case.object.title == "berth-33")
            .unwrap();
        assert!(
            Neighborhood::new(&model, case)
                .markdown(false)
                .unwrap()
                .contains("[+28 more](../harbour/index.md#ownership)")
        );
        let beneath = lines(&model, "harbour");
        assert_eq!(beneath.len(), 1 + MAX_CHILDREN + 1);
        assert_eq!(
            beneath.last().unwrap(),
            "    - [+30 more](-/ownership/index.md)"
        );
    }

    #[test]
    fn a_long_chain_of_ancestors_keeps_its_ends() {
        let names: Vec<String> =
            (0..12).map(|index| format!("level-{index:02}")).collect();
        let cases: Vec<(&str, Option<&str>)> = names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                (
                    name.as_str(),
                    index.checked_sub(1).map(|above| names[above].as_str()),
                )
            })
            .collect();
        let model = model(&cases);
        let chain = lines(&model, "level-11");
        assert_eq!(chain.len(), 1 + 1 + 5 + 1, "{chain:#?}");
        assert!(chain[0].contains("level-00"));
        assert!(chain[1].contains("+5 more"));
        assert!(chain[2].contains("level-06"));
        assert!(chain[7].contains("**level-11**"));
    }
}
