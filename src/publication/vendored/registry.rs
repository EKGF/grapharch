//! The known vocabularies GraphArch recognises, as the shipped registry data
//! describes them.
use {
    super::{canonical::CanonicalHash, term_digest::TermDigests},
    crate::publication::{
        reference::{
            NamespaceTarget,
            NamespaceTargets,
            TermNamespace,
            TermPage,
        },
        repository::forge::ForgeRepository,
    },
    oxrdf::NamedNode,
};

/// The registry: the hand-maintained vocabulary descriptions and the
/// generated hashes and term digests the maintainer refresh retrieves.
pub(super) const DESCRIPTIONS: &str =
    include_str!("../../../docs/other/ontology/known-vocabularies.ttl");
pub(super) const DIGESTS: &str =
    include_str!("../../../docs/other/ontology/known-vocabulary-digests.ttl");

/// Every known vocabulary.
#[derive(Clone, Debug)]
pub(crate) struct Registry {
    // bounded: the shipped registry.
    pub(super) vocabularies: Vec<KnownVocabulary>,
}

/// One well-known vocabulary.
#[derive(Clone, Debug)]
pub(crate) struct KnownVocabulary {
    pub(crate) node:            NamedNode,
    pub(crate) label:           String,
    /// The ontology IRIs it is published under; the first is preferred.
    pub(crate) ontologies:      Vec<NamedNode>,
    /// The namespaces of its terms; the first is the preferred one.
    pub(crate) namespaces:      Vec<String>,
    pub(crate) prefix:          String,
    pub(crate) specification:   NamedNode,
    /// The URL of a term, with `{localName}` for the term's local name.
    pub(crate) anchor_template: Option<String>,
    pub(crate) publisher:       String,
    pub(crate) license:         NamedNode,
    /// The forge repository where it is maintained, when known.
    pub(crate) authoritative:   Option<ForgeRepository>,
    pub(crate) family:          Option<NamedNode>,
    /// Newest first.
    pub(crate) versions:        Vec<KnownVersion>,
}

/// One published version of a known vocabulary.
#[derive(Clone, Debug)]
pub(crate) struct KnownVersion {
    pub(crate) node:          NamedNode,
    pub(crate) label:         String,
    pub(crate) version_iri:   Option<NamedNode>,
    /// `YYYY-MM-DD`.
    pub(crate) issued:        Option<String>,
    pub(crate) distributions: Vec<Distribution>,
}

/// One official serialization of a version.
#[derive(Clone, Debug)]
pub(crate) struct Distribution {
    pub(crate) node:      NamedNode,
    pub(crate) retrieved: NamedNode,
    pub(crate) hash:      Option<CanonicalHash>,
    pub(crate) terms:     TermDigests,
}

impl Registry {
    /// The registry shipped with GraphArch.
    pub(crate) fn shipped() -> anyhow::Result<Self> {
        Self::parse(DESCRIPTIONS, DIGESTS)
    }

    pub(crate) fn vocabularies(&self) -> &[KnownVocabulary] {
        &self.vocabularies
    }

    /// The vocabulary whose ontology IRI is `ontology`; a trailing `#` or
    /// `/` does not distinguish them.
    pub(crate) fn by_ontology(
        &self,
        ontology: &NamedNode,
    ) -> Option<&KnownVocabulary> {
        let wanted = bare(ontology.as_str());
        self.vocabularies.iter().find(|vocabulary| {
            vocabulary
                .ontologies
                .iter()
                .any(|ontology| bare(ontology.as_str()) == wanted)
        })
    }
}

impl KnownVocabulary {
    /// The version whose distribution has `hash`.
    pub(crate) fn version_with(
        &self,
        hash: &CanonicalHash,
    ) -> Option<&KnownVersion> {
        self.versions.iter().find(|version| {
            version
                .distributions
                .iter()
                .any(|distribution| distribution.hash.as_ref() == Some(hash))
        })
    }

    /// The version a modified copy is compared with: the one its
    /// `owl:versionIRI` names, else the newest.
    pub(crate) fn compared_version(
        &self,
        version_iri: Option<&NamedNode>,
    ) -> Option<&KnownVersion> {
        version_iri
            .and_then(|iri| {
                self.versions
                    .iter()
                    .find(|version| version.version_iri.as_ref() == Some(iri))
            })
            .or_else(|| self.versions.first())
    }
}

impl KnownVersion {
    /// The term digests of the version's first distribution that has any.
    pub(crate) fn terms(&self) -> Option<&TermDigests> {
        self.distributions
            .iter()
            .map(|distribution| &distribution.terms)
            .find(|terms| !terms.is_empty())
    }
}

impl Registry {
    /// The vocabulary whose namespace `iri` is in.
    pub(crate) fn by_term(&self, iri: &str) -> Option<&KnownVocabulary> {
        self.vocabularies.iter().find(|vocabulary| {
            super::term_digest::local_name(iri, &vocabulary.namespaces)
                .is_some()
        })
    }

    /// The official specification URL of the term `iri`: its anchor when
    /// the specification has one per term, else the specification.
    pub(crate) fn term_href(&self, iri: &str) -> Option<String> {
        self.by_term(iri)
            .map(|vocabulary| vocabulary.term_href(iri))
    }
}

impl Registry {
    /// Map each known vocabulary's namespaces to its official specification,
    /// where no registered website documents them.
    pub(crate) fn add_term_targets(
        &self,
        targets: &mut NamespaceTargets,
    ) -> anyhow::Result<()> {
        for vocabulary in &self.vocabularies {
            for namespace in &vocabulary.namespaces {
                targets.add_unmapped(NamespaceTarget {
                    namespace: TermNamespace::try_new(namespace)?,
                    page:      TermPage::Specification {
                        specification: url::Url::parse(
                            vocabulary.specification.as_str(),
                        )?,
                        anchor:        vocabulary.anchor_template.clone(),
                    },
                })?;
            }
        }
        Ok(())
    }
}

impl KnownVocabulary {
    /// The specification URL of the term `iri` of this vocabulary.
    pub(crate) fn term_href(&self, iri: &str) -> String {
        match (
            &self.anchor_template,
            super::term_digest::local_name(iri, &self.namespaces),
        ) {
            (Some(template), Some(local)) => {
                template.replace("{localName}", local)
            },
            _ => self.specification.as_str().to_owned(),
        }
    }
}

fn bare(iri: &str) -> &str { iri.trim_end_matches(['#', '/']) }
