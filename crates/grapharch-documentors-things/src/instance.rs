//! What the RDF files state about one resource that is not a term.
use {
    anyhow::Result,
    grapharch_core::{
        anonymous_order::AnonymousOrder,
        namespace::{NAMESPACE, RDF_TYPE},
        plain_text::PlainText,
        resource_name::ResourceName,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
};

/// Namespaces whose classes make a resource a term of a vocabulary.
const TERM_NAMESPACES: [&str; 5] = [
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
    "http://www.w3.org/2000/01/rdf-schema#",
    "http://www.w3.org/2002/07/owl#",
    "http://www.w3.org/2004/02/skos/core#",
    "http://www.w3.org/ns/shacl#",
];
pub(crate) const NAMED_INDIVIDUAL: &str =
    "http://www.w3.org/2002/07/owl#NamedIndividual";
pub(crate) const SAME_AS: &str = "http://www.w3.org/2002/07/owl#sameAs";
/// Most other names that are read of one resource.
const MAX_SAME: usize = 1024;

/// A resource that may have a page, with the files that describe it.
pub struct Candidate {
    pub iri:   NamedNode,
    /// Relative to the source root, in path order.
    // bounded: the discovery source budget.
    pub files: Vec<String>,
}

/// One instance of a class that is not of a vocabulary of terms.
#[derive(Clone, Debug)]
pub struct Instance {
    pub(crate) iri:     NamedNode,
    /// Its classes in IRI order, without `owl:NamedIndividual`.
    // bounded: the types one resource states.
    pub(crate) classes: Vec<NamedNode>,
    pub(crate) name:    ResourceName,
    /// The resources it states to be the same thing.
    // bounded: MAX_SAME.
    pub(crate) same: Vec<NamedNode>,
    /// How much it states besides its types and what it is the same as.
    pub(crate) facts:   usize,
    // bounded: the discovery source budget.
    pub(crate) files:   Vec<String>,
}

impl Instance {
    /// Whether an instance of `class` is a term of a vocabulary.
    pub fn is_term_class(class: &NamedNode) -> bool {
        class.as_str() != NAMED_INDIVIDUAL &&
            TERM_NAMESPACES
                .iter()
                .any(|namespace| class.as_str().starts_with(namespace))
    }

    /// Read what all files state about `candidate`; `None` when one of them
    /// makes it a term, or a setting of GraphArch.
    pub(crate) async fn read(
        view: &RevisionView,
        candidate: Candidate,
    ) -> Result<Option<Self>> {
        let mut instance = Self {
            iri:     candidate.iri,
            classes: Vec::new(),
            name:    ResourceName::default(),
            same:    Vec::new(),
            facts:   0,
            files:   candidate.files,
        };
        let mut rows = view.statements(&instance.iri).await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(predicate) = &row["predicate"] else {
                continue
            };
            let value = &row["value"];
            if predicate.as_str().starts_with(NAMESPACE) {
                // GraphArch's own statements and settings say nothing about
                // the thing.
                continue;
            }
            match value {
                Term::NamedNode(class)
                    if predicate.as_str() == RDF_TYPE &&
                        !AnonymousOrder::is_anonymous(value) =>
                {
                    if Self::is_term_class(class) ||
                        class.as_str().starts_with(NAMESPACE)
                    {
                        return Ok(None);
                    }
                    if class.as_str() != NAMED_INDIVIDUAL {
                        instance.classes.push(class.clone());
                    }
                },
                Term::NamedNode(other)
                    if predicate.as_str() == SAME_AS &&
                        !AnonymousOrder::is_anonymous(value) =>
                {
                    if instance.same.len() < MAX_SAME {
                        instance.same.push(other.clone());
                    }
                },
                _ => {
                    instance.facts += 1;
                    instance.name.observe(predicate, value);
                },
            }
        }
        instance.classes.sort();
        instance.classes.dedup();
        Ok(Some(instance))
    }

    /// Whether it says nothing that `main`, the same thing, does not.
    pub(crate) fn only_names(&self, main: &Self) -> bool {
        self.facts == 0 &&
            self.classes
                .iter()
                .all(|class| main.classes.contains(class))
    }

    /// The files that describe it, as links to their pages.
    pub(crate) fn described_in(&self) -> String {
        if self.files.is_empty() {
            return String::new();
        }
        let files: Vec<String> = self
            .files
            .iter()
            .map(|file| format!("[{}](</{file}>)", PlainText::new(file).cell()))
            .collect(); // bounded: the discovery source budget.
        format!("\n\n**Described in:** {}\n", files.join(", "))
    }

    /// How much it states, except what it is the same as.
    pub(crate) fn weight(&self) -> usize { self.facts + self.classes.len() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_is_named_as_text() {
        let mut quay = crate::thing::tests::instance("quay", "Berth", 1, &[]);
        quay.files = vec!["a_b (1).ttl".into()];
        assert_eq!(
            quay.described_in(),
            "\n\n**Described in:** [a\\_b (1).ttl](</a_b (1).ttl>)\n"
        );
        quay.files.clear();
        assert!(quay.described_in().is_empty());
    }
}
