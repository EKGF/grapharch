//! Display namespace bindings retained as source RDF, independent of parser
//! prefix spellings. These labels never change a resource's canonical IRI.
//!
//! Precedence, highest first: an ontology's `vann:preferredNamespacePrefix`,
//! its `sh:declare` aliases, the Turtle `@prefix` directives of the source
//! files (read from the files, since a parser keeps none in the graph), and
//! the well-known vocabularies. A conflict within one level withdraws the
//! prefix, so its IRIs are shown in full, and is reported as a
//! `PrefixConflict` quality issue (`NamespaceBindings::conflicts`).
use {
    super::source_prefixes::{PrefixConflicts, SourcePrefixes},
    anyhow::{Result, ensure},
    grapharch_core::{dataset::Dataset, view::RevisionView},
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
/// different namespaces withdraw it.
#[derive(Clone, Debug)]
pub struct NamespaceBindings {
    // bounded: well-known entries plus the source declaration budget.
    bindings:  BTreeMap<String, String>,
    declared:  BTreeSet<String>,
    /// Preferred prefixes to their namespace and declaring ontology.
    preferred: BTreeMap<String, (String, String)>,
    /// Prefixes withdrawn by a conflict.
    conflicts: PrefixConflicts,
}

impl NamespaceBindings {
    /// Bindings for the well-known vocabularies only.
    pub fn well_known() -> Self {
        Self {
            bindings:  WELL_KNOWN
                .iter()
                .map(|(namespace, prefix)| {
                    ((*namespace).to_owned(), (*prefix).to_owned())
                })
                .collect(),
            declared:  BTreeSet::new(),
            preferred: BTreeMap::new(),
            conflicts: PrefixConflicts::default(),
        }
    }

    /// Add a publication default. It replaces a well-known binding of the
    /// same namespace or prefix, never a source declaration: a default whose
    /// namespace or prefix is already declared is not applied.
    pub fn with_default(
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
    pub fn declare(&mut self, namespace: &str, prefix: &str) -> Result<()> {
        self.declare_from(namespace, prefix, "a source declaration")
    }

    /// [`Self::declare`], naming where the declaration is made. A prefix
    /// already declared for another namespace is withdrawn from both.
    pub(crate) fn declare_from(
        &mut self,
        namespace: &str,
        prefix: &str,
        origin: &str,
    ) -> Result<()> {
        NamedNode::new(namespace)?;
        ensure!(
            !prefix.is_empty(),
            "source namespace prefix cannot be empty"
        );
        let other = self
            .bindings
            .iter()
            .find(|(existing, bound)| {
                *bound == prefix &&
                    *existing != namespace &&
                    self.declared.contains(*existing)
            })
            .map(|(existing, _)| existing.clone());
        if let Some(other) = &other {
            let first = self
                .preferred
                .get(prefix)
                .map_or("a source declaration", |(_, owner)| {
                    owner.as_str()
                })
                .to_owned();
            self.conflicts.record(prefix, other, &first);
        }
        if other.is_some() || self.conflicts.withdraws(prefix) {
            self.conflicts.record(prefix, namespace, origin);
            self.bindings.retain(|_, bound| bound != prefix);
            return Ok(())
        }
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
    pub fn declare_alias(
        &mut self,
        namespace: &str,
        prefix: &str,
    ) -> Result<()> {
        self.declare_alias_from(namespace, prefix, "a source declaration")
    }

    /// [`Self::declare_alias`], naming where the alias is declared.
    pub(crate) fn declare_alias_from(
        &mut self,
        namespace: &str,
        prefix: &str,
        origin: &str,
    ) -> Result<()> {
        if self.declared.contains(namespace) {
            return Ok(())
        }
        self.declare_from(namespace, prefix, origin)
    }

    /// The namespace and prefix one row declares. A declaration that cannot
    /// be used is recorded and binds nothing.
    fn declaration(
        &mut self,
        ontology: &Term,
        namespace: &Term,
        prefix: &Term,
    ) -> Option<(String, String)> {
        let refused = match (namespace, prefix) {
            (Term::Literal(namespace), Term::Literal(prefix)) => {
                let (namespace, prefix) = (namespace.value(), prefix.value());
                if NamedNode::new(namespace).is_err() {
                    format!("{ontology} declares {namespace:?} as a namespace")
                } else if prefix.is_empty() ||
                    prefix.contains(|c: char| c.is_whitespace() || c == ':')
                {
                    format!("{ontology} declares {prefix:?} as a prefix")
                } else if self.declared.len() >= DECLARATION_BUDGET &&
                    !self.declared.contains(namespace)
                {
                    Self::over_budget()
                } else {
                    return Some((namespace.to_owned(), prefix.to_owned()))
                }
            },
            _ => {
                format!(
                    "{ontology} declares a resource as a namespace or prefix"
                )
            },
        };
        self.conflicts.refuse(refused);
        None
    }

    fn over_budget() -> String {
        format!(
            "the ontologies declare more than {DECLARATION_BUDGET} namespaces"
        )
    }

    /// Apply every `sh:declare` binding of the ontologies in a view.
    pub async fn read_declarations(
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
                "SELECT DISTINCT ?ontology ?namespace ?prefix WHERE {{ \
                 {pattern} }} ORDER BY ?namespace ?prefix ?ontology LIMIT {}",
                DECLARATION_BUDGET + 1
            ))
            .await?;
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            count += 1;
            if count > DECLARATION_BUDGET {
                self.conflicts.refuse(Self::over_budget());
                break;
            }
            let Some((namespace, prefix)) = self.declaration(
                &row["ontology"],
                &row["namespace"],
                &row["prefix"],
            ) else {
                continue;
            };
            // Several local aliases for one namespace are legal. The rows are
            // ordered, so the first lexical alias wins deterministically.
            self.declare_alias_from(
                &namespace,
                &prefix,
                &row["ontology"].to_string(),
            )?;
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
        if let Some((other, (_, owner))) = self
            .preferred
            .iter()
            .find(|(other, (bound, _))| bound == namespace && *other != prefix)
        {
            // One namespace, two preferred prefixes: the first is kept.
            let (other, owner) = (other.clone(), owner.clone());
            self.conflicts.record(
                &format!("{other}/{prefix}"),
                namespace,
                &owner,
            );
            self.conflicts.record(
                &format!("{other}/{prefix}"),
                namespace,
                ontology,
            );
            return Ok(())
        }
        self.declare_from(namespace, prefix, ontology)?;
        if self.conflicts.withdraws(prefix) {
            return Ok(())
        }
        self.preferred.insert(
            prefix.to_owned(),
            (namespace.to_owned(), ontology.to_owned()),
        );
        Ok(())
    }

    /// Apply every ontology's `vann:preferredNamespaceUri` and
    /// `vann:preferredNamespacePrefix` in a view.
    pub async fn read_preferred(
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
            let Some((namespace, prefix)) = self.declaration(
                &row["ontology"],
                &row["namespace"],
                &row["prefix"],
            ) else {
                continue;
            };
            self.prefer(&namespace, &prefix, &row["ontology"].to_string())?;
        }
        Ok(self)
    }

    /// Add the source files' prefix directives below every declaration: a
    /// namespace or prefix an ontology already declares keeps its binding.
    pub fn with_source_prefixes(mut self, sources: &SourcePrefixes) -> Self {
        self.conflicts.merge(sources.conflicts());
        for (prefix, namespace) in sources.iter() {
            if self.conflicts.withdraws(prefix) {
                continue;
            }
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

    /// The prefixes withdrawn by conflicts, to report as quality issues.
    pub fn conflicts(&self) -> &PrefixConflicts { &self.conflicts }

    /// The display map consumed by documentors: namespace to prefix.
    pub fn into_map(self) -> BTreeMap<String, String> { self.bindings }

    fn release(&mut self, namespace: &str, prefix: &str) {
        self.bindings
            .retain(|existing, bound| existing == namespace || bound != prefix);
    }
}

#[cfg(test)]
mod tests;
