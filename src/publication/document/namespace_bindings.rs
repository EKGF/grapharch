//! Display namespace bindings retained as source RDF, independent of parser
//! prefix spellings. These labels never change a resource's canonical IRI.
//!
//! Precedence, highest first: an ontology's `vann:preferredNamespacePrefix`,
//! its `sh:declare` aliases, the Turtle `@prefix` directives of the source
//! files (read from the files, since a parser keeps none in the graph), and
//! the well-known vocabularies. Conflicts within one level are a typed
//! [`PrefixConflict`].
use {
    super::source_prefixes::{PrefixConflict, SourcePrefixes},
    crate::publication::{dataset::Dataset, view::RevisionView},
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

/// Prefixes of widely reused vocabularies, applied to every publication.
/// Source declarations outrank them.
const WELL_KNOWN: [(&str, &str); 23] = [
    (
        "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
        "rdf",
    ),
    ("http://www.w3.org/2000/01/rdf-schema#", "rdfs"),
    ("http://www.w3.org/2002/07/owl#", "owl"),
    ("http://www.w3.org/2001/XMLSchema#", "xsd"),
    ("http://www.w3.org/ns/shacl#", "sh"),
    ("http://www.w3.org/2004/02/skos/core#", "skos"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    ("http://purl.org/dc/terms/", "dct"),
    ("http://www.w3.org/ns/dcat#", "dcat"),
    ("http://www.w3.org/ns/prov#", "prov"),
    ("http://purl.org/vocab/vann/", "vann"),
    ("http://xmlns.com/foaf/0.1/", "foaf"),
    ("https://schema.org/", "schema"),
    ("http://www.w3.org/2006/time#", "time"),
    ("http://www.w3.org/ns/odrl/2/", "odrl"),
    ("http://www.w3.org/ns/org#", "org"),
    ("http://www.w3.org/ns/dx/prof/", "prof"),
    ("http://www.w3.org/ns/dx/prof/role/", "role"),
    (
        "https://www.omg.org/spec/Commons/PartiesAndSituations/",
        "cmns-pts",
    ),
    (
        "https://www.omg.org/spec/Commons/RolesAndCompositions/",
        "cmns-rlcmp",
    ),
    (
        "https://www.omg.org/spec/Commons/Organizations/",
        "cmns-org",
    ),
    (
        "https://www.omg.org/spec/Commons/Classifiers/",
        "cmns-cls",
    ),
    (
        "https://www.omg.org/spec/Commons/Designators/",
        "cmns-dsg",
    ),
];

/// Maximum explicit source declarations read for one publication.
const DECLARATION_BUDGET: usize = 256;

/// Namespace-to-prefix display bindings with deterministic precedence:
/// source declarations outrank publication defaults, which outrank the
/// well-known vocabularies. Two source declarations of one prefix for
/// different namespaces are an error.
#[derive(Clone, Debug)]
pub(crate) struct NamespaceBindings {
    // bounded: well-known entries plus the source declaration budget.
    bindings:  BTreeMap<String, String>,
    declared:  BTreeSet<String>,
    /// Preferred prefixes to their namespace and declaring ontology.
    preferred: BTreeMap<String, (String, String)>,
}

impl NamespaceBindings {
    /// Bindings for the well-known vocabularies only.
    pub(crate) fn well_known() -> Self {
        Self {
            bindings:  WELL_KNOWN
                .iter()
                .map(|(namespace, prefix)| {
                    ((*namespace).to_owned(), (*prefix).to_owned())
                })
                .collect(),
            declared:  BTreeSet::new(),
            preferred: BTreeMap::new(),
        }
    }

    /// Add a publication default. It replaces a well-known binding of the
    /// same namespace or prefix, never a source declaration: a default whose
    /// namespace or prefix is already declared is not applied.
    pub(crate) fn with_default(
        mut self,
        namespace: impl Into<String>,
        prefix: impl Into<String>,
    ) -> Self {
        let (namespace, prefix) = (namespace.into(), prefix.into());
        let claimed = self.declared.contains(&namespace) ||
            self.bindings.iter().any(|(existing, bound)| {
                bound == &prefix && self.declared.contains(existing)
            });
        if !claimed {
            self.release(&namespace, &prefix);
            self.bindings.insert(namespace, prefix);
        }
        self
    }

    /// Record a source declaration. It outranks any non-source binding of the
    /// same namespace or prefix.
    pub(crate) fn declare(
        &mut self,
        namespace: &str,
        prefix: &str,
    ) -> Result<()> {
        NamedNode::new(namespace)?;
        ensure!(
            !prefix.is_empty(),
            "source namespace prefix cannot be empty"
        );
        ensure!(
            !self.bindings.iter().any(|(existing, bound)| {
                bound == prefix &&
                    existing != namespace &&
                    self.declared.contains(existing)
            }),
            "namespace prefix {prefix} is declared for several namespaces"
        );
        ensure!(
            self.declared.len() < DECLARATION_BUDGET ||
                self.declared.contains(namespace),
            "source namespace declaration budget exceeded"
        );
        self.release(namespace, prefix);
        self.bindings
            .insert(namespace.to_owned(), prefix.to_owned());
        self.declared.insert(namespace.to_owned());
        Ok(())
    }

    /// Record a further alias unless its namespace is already declared, so an
    /// ontology's own declaration is never replaced by another's alias.
    pub(crate) fn declare_alias(
        &mut self,
        namespace: &str,
        prefix: &str,
    ) -> Result<()> {
        if self.declared.contains(namespace) {
            return Ok(())
        }
        self.declare(namespace, prefix)
    }

    /// Apply every `sh:declare` binding of the ontologies in a view.
    pub(crate) async fn read_declarations(
        mut self,
        dataset: &Dataset,
        view: &RevisionView,
    ) -> Result<Self> {
        let pattern = view.pattern(
            "?ontology a <http://www.w3.org/2002/07/owl#Ontology> ; \
             <http://www.w3.org/ns/shacl#declare> ?declaration . \
             ?declaration <http://www.w3.org/ns/shacl#prefix> ?prefix ; \
             <http://www.w3.org/ns/shacl#namespace> ?namespace",
            0,
        );
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?namespace ?prefix WHERE {{ {pattern} }} \
                 ORDER BY ?namespace ?prefix LIMIT {}",
                DECLARATION_BUDGET + 1
            ))
            .await?;
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            count += 1;
            ensure!(
                count <= DECLARATION_BUDGET,
                "source namespace declaration budget exceeded"
            );
            let (Term::Literal(namespace), Term::Literal(prefix)) =
                (&row["namespace"], &row["prefix"])
            else {
                anyhow::bail!(
                    "sh:declare namespace and prefix must be literals"
                )
            };
            // Several local aliases for one namespace are legal. The rows are
            // ordered, so the first lexical alias wins deterministically.
            self.declare_alias(namespace.value(), prefix.value())?;
        }
        Ok(self)
    }

    /// Record an ontology's preferred namespace prefix. One namespace with
    /// two preferred prefixes, or one prefix preferred for two namespaces,
    /// is a [`PrefixConflict`].
    pub(crate) fn prefer(
        &mut self,
        namespace: &str,
        prefix: &str,
        ontology: &str,
    ) -> Result<()> {
        let conflict = |first: (String, String)| {
            PrefixConflict {
                prefix: prefix.to_owned(),
                first,
                second: (namespace.to_owned(), ontology.to_owned()),
            }
        };
        if let Some((bound, owner)) = self.preferred.get(prefix) &&
            bound != namespace
        {
            return Err(conflict((bound.clone(), owner.clone())).into());
        }
        if let Some((other, (_, owner))) = self
            .preferred
            .iter()
            .find(|(other, (bound, _))| bound == namespace && *other != prefix)
        {
            return Err(PrefixConflict {
                prefix: format!("{other}/{prefix}"),
                first:  (namespace.to_owned(), owner.clone()),
                second: (namespace.to_owned(), ontology.to_owned()),
            }
            .into());
        }
        self.declare(namespace, prefix)?;
        self.preferred.insert(
            prefix.to_owned(),
            (namespace.to_owned(), ontology.to_owned()),
        );
        Ok(())
    }

    /// Apply every ontology's `vann:preferredNamespaceUri` and
    /// `vann:preferredNamespacePrefix` in a view.
    pub(crate) async fn read_preferred(
        mut self,
        dataset: &Dataset,
        view: &RevisionView,
    ) -> Result<Self> {
        let pattern = view.pattern(
            "?ontology a <http://www.w3.org/2002/07/owl#Ontology> ; \
             <http://purl.org/vocab/vann/preferredNamespaceUri> ?namespace ; \
             <http://purl.org/vocab/vann/preferredNamespacePrefix> ?prefix",
            0,
        );
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?ontology ?namespace ?prefix WHERE {{ \
                 {pattern} }} ORDER BY ?ontology ?namespace ?prefix LIMIT {}",
                DECLARATION_BUDGET + 1
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let (Term::Literal(namespace), Term::Literal(prefix)) =
                (&row["namespace"], &row["prefix"])
            else {
                anyhow::bail!(
                    "preferred namespace declarations must be literals"
                )
            };
            self.prefer(
                namespace.value(),
                prefix.value(),
                &row["ontology"].to_string(),
            )?;
        }
        Ok(self)
    }

    /// Add the source files' prefix directives below every declaration: a
    /// namespace or prefix an ontology already declares keeps its binding.
    pub(crate) fn with_source_prefixes(
        mut self,
        sources: &SourcePrefixes,
    ) -> Self {
        for (prefix, namespace) in sources.iter() {
            let claimed = self.declared.contains(namespace) ||
                self.bindings.iter().any(|(existing, bound)| {
                    bound == prefix && self.declared.contains(existing)
                });
            if !claimed {
                self.release(namespace, prefix);
                self.bindings
                    .insert(namespace.to_owned(), prefix.to_owned());
            }
        }
        self
    }

    /// The display map consumed by documentors: namespace to prefix.
    pub(crate) fn into_map(self) -> BTreeMap<String, String> { self.bindings }

    fn release(&mut self, namespace: &str, prefix: &str) {
        self.bindings
            .retain(|existing, bound| existing == namespace || bound != prefix);
    }
}

#[cfg(test)]
mod tests;
