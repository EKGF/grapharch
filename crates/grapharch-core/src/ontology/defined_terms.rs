//! The classes and properties an ontology defines, among those its files
//! declare.
use {
    crate::view::RevisionView,
    anyhow::Result,
    oxrdf::{NamedNode, Term},
    std::collections::BTreeSet,
};

const IS_DEFINED_BY: &str = "http://www.w3.org/2000/01/rdf-schema#isDefinedBy";

/// The classes and properties of one ontology, by kind, each kind in IRI
/// order.
///
/// A term belongs to the ontology it is `rdfs:isDefinedBy`. One that names no
/// ontology belongs to the one whose IRI it extends with a name of its own:
/// authors often mark only some of an ontology's terms. A term of several
/// kinds, which OWL 2 allows for a class that is also a property, is listed
/// once, under the first of these kinds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DefinedTerms {
    // bounded: the declared terms of one ontology's files.
    pub classes:             Vec<NamedNode>,
    pub object_properties:   Vec<NamedNode>,
    pub datatype_properties: Vec<NamedNode>,
}

/// One declared subject, with what decides whose it is.
struct Declared {
    subject:  NamedNode,
    kinds:    BTreeSet<Kind>,
    definers: BTreeSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Class,
    ObjectProperty,
    DatatypeProperty,
}

impl Kind {
    fn of(term: &Term) -> Option<Self> {
        let Term::NamedNode(kind) = term else {
            return None;
        };
        match kind.as_str() {
            "http://www.w3.org/2002/07/owl#Class" => Some(Self::Class),
            "http://www.w3.org/2002/07/owl#ObjectProperty" => {
                Some(Self::ObjectProperty)
            },
            "http://www.w3.org/2002/07/owl#DatatypeProperty" => {
                Some(Self::DatatypeProperty)
            },
            _ => None,
        }
    }
}

impl DefinedTerms {
    /// The terms that `ontology` defines in `view`.
    pub async fn read(
        view: &RevisionView,
        ontology: &NamedNode,
    ) -> Result<Self> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?subject ?kind ?definer WHERE {{ VALUES \
                 ?kind {{ <http://www.w3.org/2002/07/owl#Class> \
                 <http://www.w3.org/2002/07/owl#ObjectProperty> \
                 <http://www.w3.org/2002/07/owl#DatatypeProperty> }} {} \
                 OPTIONAL {{ {} }} FILTER(isIRI(?subject)) }} ORDER BY \
                 ?subject",
                view.pattern("?subject a ?kind", 0),
                view.pattern(&format!("?subject <{IS_DEFINED_BY}> ?definer"), 1)
            ))
            .await?;
        let mut terms = Self::default();
        let mut current: Option<Declared> = None;
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(subject), Some(kind)) =
                (&row["subject"], Kind::of(&row["kind"]))
            else {
                continue;
            };
            if current
                .as_ref()
                .is_none_or(|declared| declared.subject != *subject)
            {
                terms.add(current.take(), ontology);
            }
            let declared = current.get_or_insert_with(|| {
                Declared {
                    subject:  subject.clone(),
                    kinds:    BTreeSet::new(),
                    definers: BTreeSet::new(),
                }
            });
            declared.kinds.insert(kind);
            // Text names no ontology.
            if let Some(Term::NamedNode(definer)) = row.get("definer") {
                declared.definers.insert(definer.as_str().to_owned());
            }
        }
        terms.add(current, ontology);
        Ok(terms)
    }

    fn add(&mut self, declared: Option<Declared>, ontology: &NamedNode) {
        let Some(declared) = declared else {
            return;
        };
        let explicit = declared.definers.contains(ontology.as_str());
        if !explicit &&
            !(declared.definers.is_empty() &&
                Self::extends(&declared.subject, ontology))
        {
            return;
        }
        let Some(kind) = declared.kinds.first() else {
            return;
        };
        match kind {
            Kind::Class => &mut self.classes,
            Kind::ObjectProperty => &mut self.object_properties,
            Kind::DatatypeProperty => &mut self.datatype_properties,
        }
        .push(declared.subject);
    }

    /// Whether `term` is `ontology`'s IRI with one name after its `#` or `/`.
    fn extends(term: &NamedNode, ontology: &NamedNode) -> bool {
        let namespace = ontology.as_str().trim_end_matches(['#', '/']);
        term.as_str()
            .strip_prefix(namespace)
            .and_then(|rest| rest.strip_prefix(['#', '/']))
            .is_some_and(|name| !name.is_empty() && !name.contains(['#', '/']))
    }

    /// Every term.
    pub fn iter(&self) -> impl Iterator<Item = &NamedNode> {
        self.classes
            .iter()
            .chain(&self.object_properties)
            .chain(&self.datatype_properties)
    }
}

#[cfg(test)]
mod tests;
