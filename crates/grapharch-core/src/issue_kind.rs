//! The kinds of quality issue GraphArch reports. Each is an
//! `ekg-data-quality:IssueKind` in the GraphArch namespace, defined with a
//! label, an explanation and its code in `ontology/issue-kinds.ttl`. A SHACL
//! validation result names its kind with `sh:sourceConstraintComponent`.
//!
//! The IRI of a kind is its code in PascalCase: the kind of
//! `use-case-unknown-parent` is `ga:UseCaseUnknownParent`.
//!
//! What a reasoner finds in the data has a kind of another vocabulary: the
//! EKGF Data Quality Ontology, SHACL, or the vocabulary of the project's own
//! shapes. Its code is a short name such as
//! `data-quality:MemberOfDisjointClasses`
//! or `shacl:MinCountConstraintComponent`, or else its IRI.
mod definition;
pub use definition::KindDefinition;
use {
    crate::namespace::{NAMESPACE, SHACL, term},
    anyhow::{Result, bail},
    inference_engine::engine::ProblemKind,
    oxrdf::NamedNode,
};

/// The definitions of every kind of issue, embedded for the check that a
/// written issue has a defined kind.
pub const DEFINITIONS: &str = include_str!("../ontology/issue-kinds.ttl");

/// The vocabularies other than GraphArch's own whose kinds have a short code.
const SHORT: [(&str, &str); 2] = [
    (
        "data-quality:",
        "https://ekgf.org/ontology/data-quality#",
    ),
    ("shacl:", SHACL),
];

/// A kind of quality issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueKind(NamedNode);

impl IssueKind {
    /// The kind of issue with `code`, such as `use-case-unknown-parent`.
    pub fn for_code(code: &str) -> Self {
        if code.contains(':') {
            let iri = SHORT
                .iter()
                .find_map(|(prefix, namespace)| {
                    Some(format!(
                        "{namespace}{}",
                        code.strip_prefix(prefix)?
                    ))
                })
                .unwrap_or_else(|| code.to_owned());
            return Self(NamedNode::new_unchecked(iri));
        }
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

    /// The kind `iri` names. In the GraphArch namespace only the name of a
    /// class of issues can be one.
    pub fn from_iri(iri: &NamedNode) -> Result<Self> {
        match iri.as_str().strip_prefix(NAMESPACE) {
            Some(local)
                if local.starts_with(|c: char| c.is_ascii_uppercase()) =>
            {
                Ok(Self(iri.clone()))
            },
            Some(_) => bail!("{iri} is not a kind of issue of GraphArch"),
            None => Ok(Self(iri.clone())),
        }
    }

    /// The IRI of this kind.
    pub fn iri(&self) -> &NamedNode { &self.0 }

    /// The code of this kind: its local name in kebab case, or the short
    /// name or IRI of one from another vocabulary.
    pub fn code(&self) -> String {
        let iri = self.0.as_str();
        let Some(local) = iri.strip_prefix(NAMESPACE) else {
            return SHORT
                .iter()
                .find_map(|(prefix, namespace)| {
                    Some(format!(
                        "{prefix}{}",
                        iri.strip_prefix(namespace)?
                    ))
                })
                .unwrap_or_else(|| iri.to_owned());
        };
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

    /// What people call a kind of another vocabulary. A kind of GraphArch has
    /// its label in `ontology/issue-kinds.ttl`.
    pub fn foreign_title(&self) -> Option<String> {
        let iri = self.0.as_str();
        if iri.starts_with(NAMESPACE) {
            return None;
        }
        // An invalid literal has the kind of a SHACL constraint, which a shape
        // can break in other ways too, so its own title does not fit all.
        if !iri.starts_with(SHACL) &&
            let Some(kind) =
                ProblemKind::ALL.iter().find(|kind| kind.iri() == iri)
        {
            return Some(kind.title().to_owned());
        }
        let local = iri
            .rsplit(['#', '/', ':'])
            .find(|part| !part.is_empty())
            .unwrap_or(iri);
        let (name, suffix) = match local.strip_suffix("ConstraintComponent") {
            Some(name) if !name.is_empty() => (name, " constraint"),
            _ => (local, ""),
        };
        let mut title = String::with_capacity(name.len() + 16);
        for letter in name.chars() {
            if letter.is_uppercase() && !title.is_empty() {
                title.push(' ');
                title.extend(letter.to_lowercase());
            } else {
                title.push(letter);
            }
        }
        Some(title + suffix)
    }

    /// Whether `ontology/issue-kinds.ttl` defines a kind with `code`.
    pub fn is_defined(code: &str) -> bool {
        DEFINITIONS.contains(&format!("skos:notation \"{code}\""))
    }
}

#[cfg(test)]
mod tests;
