//! The prefixes documents declare, and those a written document names its
//! terms under.
use {
    iri_namespace::{
        NameSyntax,
        PrefixBinding,
        PrefixLabel,
        PrefixMap,
        RedeclarationPolicy,
    },
    iri_rfc3987::{Iri, IriRef},
};

/// Prefix bindings in declaration order; the first binding of a prefix
/// stays.
#[derive(Clone, Debug)]
pub struct Prefixes(
    // bounded: the prefix bound of each document read.
    PrefixMap,
);

impl Default for Prefixes {
    fn default() -> Self { Self(PrefixMap::new(RedeclarationPolicy::Reject)) }
}

impl Prefixes {
    /// Bind `label` to `namespace` unless it is bound already. A binding
    /// that is no prefix of any RDF syntax only abbreviates, so it is left
    /// out rather than refused.
    pub fn declare(&mut self, label: &str, namespace: &str) {
        if self.0.get(label).is_some() {
            return;
        }
        if let Ok(label) = PrefixLabel::try_new(label.to_owned()) &&
            let Ok(namespace) = IriRef::parse_owned(namespace.to_owned())
        {
            // The label is unbound, so the map cannot refuse it.
            let _ = self.0.declare(label, namespace);
        }
    }

    /// Add the bindings of `other` whose prefixes are not bound yet.
    pub fn extend(&mut self, other: &Self) {
        for (label, namespace) in other.iter() {
            self.declare(label, namespace);
        }
    }

    /// Each prefix, empty for the default one, with its namespace.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|binding| {
            (
                binding.label().as_str(),
                binding.namespace().as_str(),
            )
        })
    }

    /// The bindings as the RDF/XML writer takes them.
    pub(super) fn map(&self) -> &PrefixMap { &self.0 }

    /// The bindings a Turtle or TriG document can declare.
    pub(super) fn turtle(
        &self,
    ) -> impl Iterator<Item = (PrefixLabel<&str>, Iri<String>)> {
        self.0
            .iter()
            .filter(|binding| binding.is_usable_in(NameSyntax::Turtle))
            .filter_map(|binding: &PrefixBinding| {
                let namespace =
                    Iri::parse_owned(binding.namespace().as_str().to_owned())
                        .ok()?;
                Some((binding.label().as_borrowed(), namespace))
            })
    }
}
