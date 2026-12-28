//! The terms the project uses without maintaining them. A label or
//! definition such a term misses is no gap in the project's sources: its own
//! vocabulary documents it.
use {
    anyhow::Result,
    grapharch_core::{dataset::Dataset, view::RevisionView},
    grapharch_known_vocabularies::Registry,
    oxrdf::{NamedNode, Term},
    std::collections::BTreeSet,
};

const OWL: &str = "http://www.w3.org/2002/07/owl#";
/// What the identifier of a resource without a name of its own starts with.
const UUID: &str = "urn:uuid:";

/// The vocabularies the project's sources use and don't contain.
pub(super) struct ForeignTerms {
    /// The namespaces of the known vocabularies among them.
    // bounded: the shipped registry.
    namespaces: Vec<String>,
    /// The other ontologies the sources import, without a final `#` or `/`.
    // bounded: one entry per imported ontology.
    imported: BTreeSet<String>,
}

impl ForeignTerms {
    /// The vocabularies no source of `view` declares as an `owl:Ontology`:
    /// those of the registry, and those a source imports.
    pub(super) async fn read(
        dataset: &Dataset,
        view: &RevisionView,
    ) -> Result<Self> {
        let declared = Self::ontologies(
            dataset,
            &view.pattern(&format!("?ontology a <{OWL}Ontology>"), 0),
        )
        .await?;
        let imported = Self::ontologies(
            dataset,
            &view.pattern(&format!("?importing <{OWL}imports> ?ontology"), 0),
        )
        .await?;
        let namespaces =
            Registry::shipped().await?.namespaces_without(|ontology| {
                declared.contains(Self::bare(ontology.as_str()))
            });
        Ok(Self {
            namespaces,
            imported: imported.difference(&declared).cloned().collect(),
        })
    }

    async fn ontologies(
        dataset: &Dataset,
        pattern: &str,
    ) -> Result<BTreeSet<String>> {
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?ontology WHERE {{ {pattern} \
                 FILTER(isIRI(?ontology)) }}"
            ))
            .await?;
        // bounded: one entry per ontology the sources name.
        let mut ontologies = BTreeSet::new();
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(ontology) = &row["ontology"] {
                ontologies.insert(Self::bare(ontology.as_str()).to_owned());
            }
        }
        Ok(ontologies)
    }

    fn bare(iri: &str) -> &str { iri.trim_end_matches(['#', '/']) }

    /// Whether the project's sources can't be expected to describe
    /// `subject`: a term of a vocabulary they only use, or a resource whose
    /// only name is a UUID.
    pub(super) fn contains(&self, subject: &NamedNode) -> bool {
        let iri = subject.as_str();
        iri.get(..UUID.len())
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case(UUID)) ||
            self.namespaces.iter().any(|namespace| {
                iri.strip_prefix(namespace.as_str())
                    .is_some_and(|name| !name.contains(['#', '/']))
            }) ||
            iri.rsplit_once(['#', '/']).is_some_and(|(namespace, _)| {
                self.imported.contains(Self::bare(namespace))
            })
    }
}
