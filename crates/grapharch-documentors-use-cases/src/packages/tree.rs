//! The use cases of a repository, as far as their packaging needs them.
use {
    super::stereotypes::Stereotypes,
    grapharch_core::{ekgid::Ekgid, package::Packaging},
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// What one use case states about its place and its packaging.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Case {
    /// The use cases it is a part of.
    pub(super) parents:     BTreeSet<NamedNode>,
    pub(super) stereotypes: BTreeSet<NamedNode>,
    /// How it says it is packaged. A value that is none of the three ways
    /// is `None`.
    pub(super) stated:      BTreeSet<Option<Packaging>>,
    /// The paths, in the repository, of the files that say it is a use
    /// case.
    pub(super) files:       BTreeSet<String>,
}

impl Case {
    /// Whether a package can name the use case `iri`: its identifier is an
    /// EKGID, and one file defines it.
    pub(super) fn identified(&self, iri: &NamedNode) -> bool {
        Ekgid::of(iri).is_some() && self.files.len() < 2
    }

    /// The file that a problem with the use case is reported in.
    pub(super) fn file(&self) -> Option<&str> {
        self.files.first().map(String::as_str)
    }
}

/// The use cases and the stereotypes of one repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Tree {
    // bounded: the use cases of the facts one build reads.
    pub(super) cases:       BTreeMap<NamedNode, Case>,
    pub(super) stereotypes: Stereotypes,
}

impl Tree {
    /// The one parent of `case`, when it is a use case of this repository.
    pub(super) fn parent<'a>(&self, case: &'a Case) -> Option<&'a NamedNode> {
        let mut parents = case.parents.iter();
        match (parents.next(), parents.next()) {
            (Some(parent), None) if self.cases.contains_key(parent) => {
                Some(parent)
            },
            _ => None,
        }
    }

    /// The parts of each use case: the use cases that have it as their one
    /// parent.
    pub(super) fn parts(&self) -> BTreeMap<&NamedNode, Vec<&NamedNode>> {
        let mut parts: BTreeMap<&NamedNode, Vec<&NamedNode>> = BTreeMap::new(); // bounded: the use cases.
        for (iri, case) in &self.cases {
            if let Some(parent) = self.parent(case) {
                parts.entry(parent).or_default().push(iri);
            }
        }
        parts
    }
}
