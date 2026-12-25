//! The modules and declarations of the collected Rust crates, as trees.
use {
    crate::{namespace::term, view::RevisionView},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::{HashMap, HashSet},
};

/// Which module or declaration holds which others.
///
/// The memberships are read once and followed here. As a property path from
/// every crate, the closure was computed again for each of its members.
#[derive(Default)]
pub struct ModuleTree {
    // bounded: MEMBERSHIPS entries in total.
    members: HashMap<NamedNode, Vec<NamedNode>>,
    count:   usize,
}

/// One module or declaration of a crate.
pub struct Member<'a> {
    pub item:  &'a NamedNode,
    /// The module or declaration that holds it; none for the crate itself.
    pub owner: Option<&'a NamedNode>,
}

impl ModuleTree {
    /// Most memberships read: more than the collector observes items.
    const MEMBERSHIPS: usize = 524_288;

    /// Read the memberships in `view`.
    pub async fn read(view: &RevisionView) -> Result<Self> {
        let mut tree = Self::default();
        for relation in ["rustModule", "rustDeclaration"] {
            let pattern =
                view.pattern(&format!("?owner {} ?item", term(relation)), 0);
            let mut rows = view
                .dataset()
                .select(format!(
                    "SELECT ?owner ?item WHERE {{ {pattern} }}"
                ))
                .await?;
            while let Some(row) = rows.next().await? {
                let (Term::NamedNode(owner), Term::NamedNode(item)) =
                    (&row["owner"], &row["item"])
                else {
                    bail!("a Rust module and its members must be IRIs");
                };
                ensure!(
                    tree.count < Self::MEMBERSHIPS,
                    "more than {} Rust modules and declarations",
                    Self::MEMBERSHIPS
                );
                tree.count += 1;
                tree.members
                    .entry(owner.clone())
                    .or_default()
                    .push(item.clone());
            }
        }
        Ok(tree)
    }

    /// `root` and everything it holds, each once for every owner and after
    /// the first of them.
    pub fn walk<'a>(&'a self, root: &'a NamedNode) -> Vec<Member<'a>> {
        let mut seen = HashSet::from([root]); // bounded: MEMBERSHIPS.
        let mut found = vec![Member { item: root, owner: None }]; // bounded: MEMBERSHIPS.
        let mut next = 0;
        let mut open = vec![root]; // bounded: MEMBERSHIPS.
        while let Some(owner) = open.get(next).copied() {
            next += 1;
            for item in self.members.get(owner).into_iter().flatten() {
                found.push(Member { item, owner: Some(owner) });
                if seen.insert(item) {
                    open.push(item);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("urn:harbour:{name}"))
    }

    #[test]
    fn a_walk_lists_every_member_once_for_each_owner() {
        let mut tree = ModuleTree::default();
        for (owner, item) in [
            ("crate", "quay"),
            ("crate", "pier"),
            ("quay", "crane"),
            ("pier", "crane"),
            ("crane", "lift"),
            // A cycle ends.
            ("lift", "quay"),
            ("elsewhere", "buoy"),
        ] {
            tree.members
                .entry(node(owner))
                .or_default()
                .push(node(item));
        }
        let root = node("crate");
        let found: Vec<(String, Option<String>)> = tree
            .walk(&root)
            .into_iter()
            .map(|member| {
                let name = |id: &NamedNode| {
                    id.as_str().trim_start_matches("urn:harbour:").to_owned()
                };
                (name(member.item), member.owner.map(name))
            })
            .collect();
        let member =
            |item: &str, owner: &str| (item.to_owned(), Some(owner.to_owned()));
        assert_eq!(found, [
            ("crate".to_owned(), None),
            member("quay", "crate"),
            member("pier", "crate"),
            member("crane", "quay"),
            member("crane", "pier"),
            member("lift", "crane"),
            member("quay", "lift"),
        ]);
    }
}
