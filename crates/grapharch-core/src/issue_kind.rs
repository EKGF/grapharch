//! The kinds of quality issue GraphArch reports. Each is an
//! `ekg-data-quality:IssueKind` in the GraphArch namespace, defined with a
//! label, an explanation and its code in `ontology/issue-kinds.ttl`. A SHACL
//! validation result names its kind with `sh:sourceConstraintComponent`.
//!
//! The IRI of a kind is its code in PascalCase: the kind of
//! `use-case-unknown-parent` is `ga:UseCaseUnknownParent`.
use {
    crate::namespace::{NAMESPACE, term},
    anyhow::{Result, bail},
    oxrdf::NamedNode,
};

/// The definitions of every kind of issue, embedded for the check that a
/// written issue has a defined kind.
pub const DEFINITIONS: &str = include_str!("../ontology/issue-kinds.ttl");

/// A kind of quality issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueKind(NamedNode);

impl IssueKind {
    /// The kind of issue with `code`, such as `use-case-unknown-parent`.
    pub fn for_code(code: &str) -> Self {
        debug_assert!(
            Self::is_defined(code),
            "issue code {code} has no kind in ontology/issue-kinds.ttl"
        );
        let local = code
            .split('-')
            .map(|word| {
                let mut letters = word.chars();
                letters.next().map_or_else(String::new, |first| {
                    first.to_ascii_uppercase().to_string() + letters.as_str()
                })
            })
            .collect::<String>();
        Self(term(&local))
    }

    /// The kind `iri` names, which must be in the GraphArch namespace.
    pub fn from_iri(iri: &NamedNode) -> Result<Self> {
        match iri.as_str().strip_prefix(NAMESPACE) {
            Some(local)
                if local.starts_with(|c: char| c.is_ascii_uppercase()) =>
            {
                Ok(Self(iri.clone()))
            },
            _ => bail!("{iri} is not a kind of issue of GraphArch"),
        }
    }

    /// The IRI of this kind.
    pub fn iri(&self) -> &NamedNode { &self.0 }

    /// The code of this kind: its local name in kebab case.
    pub fn code(&self) -> String {
        let local = &self.0.as_str()[NAMESPACE.len()..];
        let mut code = String::with_capacity(local.len() + 8);
        for (index, letter) in local.chars().enumerate() {
            if letter.is_ascii_uppercase() {
                if index > 0 {
                    code.push('-');
                }
                code.push(letter.to_ascii_lowercase());
            } else {
                code.push(letter);
            }
        }
        code
    }

    /// Whether `ontology/issue-kinds.ttl` defines a kind with `code`.
    pub fn is_defined(code: &str) -> bool {
        DEFINITIONS.contains(&format!("skos:notation \"{code}\""))
    }
}

#[cfg(test)]
mod tests;
