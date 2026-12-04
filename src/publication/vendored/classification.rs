//! The pure decision whether an ontology found in a repository is vendored
//! or the project's own.
use {
    super::{
        evidence::OntologyEvidence,
        overrides::VendoringOverrides,
        registry::{KnownVersion, KnownVocabulary, Registry},
        term_digest::TermDiff,
    },
    crate::publication::repository::forge::ForgeRepository,
    oxrdf::NamedNode,
};

/// What a decision is taken from.
pub(crate) struct ProvenanceInput<'a> {
    pub(crate) ontology:   &'a NamedNode,
    /// The copy's content; read only when the registry knows the IRI.
    pub(crate) evidence:   Option<&'a OntologyEvidence>,
    /// The forge repository the build documents.
    pub(crate) repository: Option<&'a ForgeRepository>,
    pub(crate) overrides:  &'a VendoringOverrides,
}

/// Whether an ontology is vendored or the project's own, with the evidence.
#[derive(Clone, Debug)]
pub(crate) enum Provenance {
    /// Not a known vocabulary.
    Own,
    /// A known vocabulary whose authoritative source is this repository.
    Authoritative {
        vocabulary: KnownVocabulary,
        repository: ForgeRepository,
    },
    /// An identical copy of a known version.
    Vendored {
        vocabulary: KnownVocabulary,
        version:    KnownVersion,
    },
    /// A known IRI whose content matches no known version.
    Modified {
        vocabulary: KnownVocabulary,
        /// The version it is compared with.
        version:    KnownVersion,
        /// Absent when the registry has no term digests for that version.
        diff:       Option<TermDiff>,
    },
    /// The overlay declares the repository authoritative for it.
    DeclaredOwn { declaration: NamedNode },
    /// The overlay declares it vendored.
    DeclaredVendored {
        declaration:   NamedNode,
        vocabulary:    Option<KnownVocabulary>,
        upstream_spec: Option<NamedNode>,
    },
}

impl Provenance {
    /// Whether the ontology is presented as an external vocabulary.
    #[cfg(test)]
    pub(crate) fn is_vendored(&self) -> bool {
        matches!(
            self,
            Self::Vendored { .. } | Self::DeclaredVendored { .. }
        )
    }

    /// The outcome's individual in the GraphArch vocabulary.
    pub(crate) fn term(&self) -> &'static str {
        match self {
            Self::Own => "OwnOntology",
            Self::Authoritative { .. } => "AuthoritativeOntology",
            Self::Vendored { .. } => "VendoredCopy",
            Self::Modified { .. } => "ModifiedCopy",
            Self::DeclaredOwn { .. } => "DeclaredOwn",
            Self::DeclaredVendored { .. } => "DeclaredVendored",
        }
    }

    /// The matched known vocabulary, if any.
    pub(crate) fn vocabulary(&self) -> Option<&KnownVocabulary> {
        match self {
            Self::Authoritative { vocabulary, .. } |
            Self::Vendored { vocabulary, .. } |
            Self::Modified { vocabulary, .. } => Some(vocabulary),
            Self::DeclaredVendored { vocabulary, .. } => vocabulary.as_ref(),
            Self::Own | Self::DeclaredOwn { .. } => None,
        }
    }

    /// The decision in one sentence.
    pub(crate) fn note(&self) -> String {
        match self {
            Self::Own => {
                "Not a known vocabulary: the project's own.".to_owned()
            },
            Self::Authoritative { vocabulary, repository } => {
                format!(
                    "{} is maintained in {}, the repository this site \
                     documents: the project's own.",
                    vocabulary.label,
                    repository.web_url()
                )
            },
            Self::Vendored { vocabulary, version } => {
                format!(
                    "Identical to {} {} published by {}.",
                    vocabulary.label, version.label, vocabulary.publisher
                )
            },
            Self::Modified { vocabulary, version, diff } => {
                format!(
                    "Differs from upstream {} {}{}.",
                    vocabulary.label,
                    version.label,
                    diff.as_ref()
                        .map(|diff| format!(": {}", diff.summary()))
                        .unwrap_or_default()
                )
            },
            Self::DeclaredOwn { declaration } => {
                format!(
                    "The site overlay declares this repository authoritative \
                     for {declaration}."
                )
            },
            Self::DeclaredVendored { declaration, .. } => {
                format!("The site overlay declares {declaration} vendored.")
            },
        }
    }
}

impl Registry {
    /// Decide the provenance of one ontology.
    pub(crate) fn decide(
        &self,
        input: &ProvenanceInput<'_>,
    ) -> anyhow::Result<Provenance> {
        if let Some(declaration) =
            input.overrides.authoritative_for(input.ontology)
        {
            return Ok(Provenance::DeclaredOwn {
                declaration: declaration.clone(),
            });
        }
        let known = self.by_ontology(input.ontology);
        if let Some(declaration) = input.overrides.vendored(input.ontology) {
            return Ok(Provenance::DeclaredVendored {
                declaration:   declaration.clone(),
                vocabulary:    known.cloned(),
                upstream_spec: input.overrides.upstream_spec().cloned(),
            });
        }
        let Some(vocabulary) = known else {
            return Ok(Provenance::Own)
        };
        if let (Some(source), Some(repository)) =
            (&vocabulary.authoritative, input.repository) &&
            source.same_repository(repository)
        {
            return Ok(Provenance::Authoritative {
                vocabulary: vocabulary.clone(),
                repository: repository.clone(),
            });
        }
        let Some(evidence) = input.evidence else {
            anyhow::bail!(
                "{} is a known vocabulary, but its content was not read",
                input.ontology
            )
        };
        if let Some(version) = vocabulary.version_with(&evidence.hash) {
            return Ok(Provenance::Vendored {
                vocabulary: vocabulary.clone(),
                version:    version.clone(),
            });
        }
        let Some(version) =
            vocabulary.compared_version(evidence.version_iri.as_ref())
        else {
            anyhow::bail!(
                "known vocabulary {} has no version",
                vocabulary.node
            )
        };
        let version = version.clone();
        let diff = version
            .terms()
            .map(|upstream| evidence.terms.diff(upstream));
        Ok(Provenance::Modified {
            vocabulary: vocabulary.clone(),
            version,
            diff,
        })
    }
}
