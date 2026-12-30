//! The known vocabularies GraphArch recognises, as the shipped registry data
//! describes them.
use {
    super::{
        canonical::CanonicalHash,
        family::{VocabularyFamily, VocabularyModule},
        term_digest::TermDigests,
    },
    grapharch_core::{
        ontology::OntologyFile,
        reference::{
            NamespaceTarget,
            NamespaceTargets,
            TermNamespace,
            TermPage,
        },
        repository::forge::ForgeRepository,
    },
    oxrdf::NamedNode,
    std::sync::Arc,
};

/// The registry: the hand-maintained vocabulary descriptions and the
/// generated hashes and term digests the maintainer refresh retrieves.
pub(super) const DESCRIPTIONS: &str =
    include_str!("../ontology/known-vocabularies.ttl");
pub(super) const DIGESTS: &str =
    include_str!("../ontology/known-vocabulary-digests.ttl");

/// The files of the GraphArch ontology that describe the known vocabularies.
pub const ONTOLOGY_FILES: [OntologyFile; 2] = [
    OntologyFile::new(
        "crates/grapharch-known-vocabularies/ontology/known-vocabularies.ttl",
        DESCRIPTIONS,
    ),
    OntologyFile::new(
        "crates/grapharch-known-vocabularies/ontology/\
         known-vocabulary-digests.ttl",
        DIGESTS,
    ),
];

/// Every known vocabulary.
#[derive(Clone, Debug)]
pub struct Registry {
    // bounded: the shipped registry.
    pub(super) vocabularies: Vec<KnownVocabulary>,
    // bounded: the shipped registry.
    pub(super) families:     Vec<VocabularyFamily>,
    // bounded: the shipped registry.
    pub(super) modules:      Vec<VocabularyModule>,
}

/// One well-known vocabulary.
#[derive(Clone, Debug)]
pub struct KnownVocabulary {
    pub(crate) node:            NamedNode,
    pub(crate) label:           String,
    /// The ontology IRIs it is published under; the first is preferred.
    pub(crate) ontologies:      Vec<NamedNode>,
    /// The namespaces of its terms; the first is the preferred one.
    pub namespaces:             Vec<String>,
    pub prefix:                 String,
    pub(crate) specification:   NamedNode,
    /// The URL of a term, with `{localName}` for the term's local name, and
    /// `{localNameInLowerCase}` for that name in lower case.
    pub(crate) anchor_template: Option<String>,
    pub(crate) publisher:       String,
    pub(crate) license:         NamedNode,
    /// The forge repository where it is maintained, when known.
    pub(crate) authoritative:   Option<ForgeRepository>,
    /// The properties of its namespaces an ontology annotates with.
    // bounded: the terms of one known vocabulary.
    pub(crate) annotations: Vec<NamedNode>,
    /// Whether its own document declares them as annotation properties.
    pub(crate) declares:        bool,
    pub(crate) family:          Option<NamedNode>,
    /// Newest first.
    pub(crate) versions:        Vec<KnownVersion>,
}

/// One published version of a known vocabulary.
#[derive(Clone, Debug)]
pub struct KnownVersion {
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
    #[cfg_attr(
        not(feature = "refresh"),
        allow(dead_code, reason = "only the refresh reads it")
    )]
    pub(crate) node:      NamedNode,
    #[cfg_attr(
        not(feature = "refresh"),
        allow(dead_code, reason = "only the refresh reads it")
    )]
    pub(crate) retrieved: NamedNode,
    pub(crate) hash:      Option<CanonicalHash>,
    pub(crate) terms:     TermDigests,
}

impl Registry {
    /// The registry shipped with GraphArch.
    pub async fn shipped() -> anyhow::Result<Self> {
        Self::parse(DESCRIPTIONS, DIGESTS).await
    }

    /// The properties an ontology annotates itself and its terms with that
    /// their own vocabulary declares as annotation properties.
    pub fn declared_annotations(&self) -> impl Iterator<Item = &NamedNode> {
        self.annotations(true)
    }

    /// The properties an ontology annotates itself and its terms with whose
    /// vocabulary doesn't say what kind of property they are.
    pub fn customary_annotations(&self) -> impl Iterator<Item = &NamedNode> {
        self.annotations(false)
    }

    fn annotations(&self, declared: bool) -> impl Iterator<Item = &NamedNode> {
        self.vocabularies
            .iter()
            .filter(move |vocabulary| vocabulary.declares == declared)
            .flat_map(|vocabulary| &vocabulary.annotations)
    }

    /// The prefixed name of a known vocabulary's term, such as
    /// `skos:definition`; `None` for any other IRI.
    pub fn prefixed_name(&self, term: &str) -> Option<String> {
        self.vocabularies.iter().find_map(|vocabulary| {
            vocabulary
                .namespaces
                .iter()
                .filter_map(|namespace| term.strip_prefix(namespace.as_str()))
                .find(|name| !name.is_empty() && !name.contains(['#', '/']))
                .map(|name| format!("{}:{name}", vocabulary.prefix))
        })
    }

    /// The namespaces of the vocabularies none of whose ontology IRIs
    /// `collected` accepts.
    pub fn namespaces_without(
        &self,
        collected: impl Fn(&NamedNode) -> bool,
    ) -> Vec<String> {
        self.vocabularies
            .iter()
            .filter(|vocabulary| !vocabulary.ontologies.iter().any(&collected))
            .flat_map(|vocabulary| vocabulary.namespaces.iter().cloned())
            .collect()
    }

    #[cfg(any(test, feature = "refresh"))]
    pub(crate) fn vocabularies(&self) -> &[KnownVocabulary] {
        &self.vocabularies
    }

    /// The vocabulary whose ontology IRI is `ontology`; a trailing `#` or
    /// `/` does not distinguish them.
    pub fn by_ontology(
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
    /// The official specification of each known vocabulary.
    pub async fn official_targets() -> anyhow::Result<Arc<NamespaceTargets>> {
        let mut targets = NamespaceTargets::default();
        Self::shipped().await?.add_term_targets(&mut targets)?;
        Ok(Arc::new(targets))
    }

    /// Map each known vocabulary's namespaces to its official specification,
    /// where no registered website documents them.
    pub fn add_term_targets(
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

fn bare(iri: &str) -> &str { iri.trim_end_matches(['#', '/']) }
