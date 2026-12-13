//! The pure decision whether an ontology found in a repository is vendored
//! or the project's own.
use {
    super::{
        evidence::OntologyEvidence,
        overrides::{VendoredOntologies, VendoringOverrides},
        registry::{KnownVersion, KnownVocabulary, Registry},
        term_digest::TermDiff,
    },
    crate::publication::core::repository::forge::ForgeRepository,
    oxrdf::NamedNode,
};

/// What the Data section shows of a vendored ontology.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VendoredListing {
    pub(crate) publisher:     Option<String>,
    pub(crate) version:       Option<String>,
    pub(crate) license:       Option<NamedNode>,
    pub(crate) specification: Option<NamedNode>,
}

impl VendoredListing {
    /// The status of a republished copy's specification: its publisher,
    /// source and licence.
    pub(crate) fn republished_status(&self) -> String {
        let or_unknown = |value: Option<String>| {
            value.unwrap_or_else(|| "unknown".to_owned())
        };
        format!(
            "Republished from {}, source: {}, licence: {}.",
            or_unknown(self.publisher.clone()),
            or_unknown(
                self.specification
                    .as_ref()
                    .map(|spec| spec.as_str().to_owned())
            ),
            or_unknown(
                self.license
                    .as_ref()
                    .map(|license| license.as_str().to_owned())
            ),
        )
    }

    /// The Markdown statement on the copy's own page.
    pub(crate) fn markdown(
        &self,
        note: &str,
        mode: VendoredOntologies,
    ) -> String {
        let mut text = format!("**External** · {note}");
        if let Some(license) = &self.license {
            text.push_str(&format!(" Licence: <{license}>."));
        }
        if mode.publishes() {
            text.push_str(
                "\n\nThis is a copy of an external vocabulary, which this \
                 site republishes with its own specification and PDF.",
            );
            if let Some(spec) = &self.specification {
                text.push_str(&format!(
                    " Its [official specification](<{spec}>) remains the \
                     authoritative source."
                ));
            }
            return text;
        }
        match &self.specification {
            Some(spec) => {
                text.push_str(&format!(
                    "\n\nThis is a copy of an external vocabulary; read its \
                     [official specification](<{spec}>). GraphArch publishes \
                     no specification of its own for it."
                ))
            },
            None => {
                text.push_str(
                    "\n\nThis is a copy of an external vocabulary; GraphArch \
                     publishes no specification of its own for it.",
                )
            },
        }
        text
    }
}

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
    pub(crate) fn is_vendored(&self) -> bool {
        matches!(
            self,
            Self::Vendored { .. } | Self::DeclaredVendored { .. }
        )
    }

    /// How a vendored ontology is listed, linking its official
    /// specification; `None` for the project's own.
    pub(crate) fn listing(&self) -> Option<VendoredListing> {
        match self {
            Self::Vendored { vocabulary, version } => {
                Some(VendoredListing {
                    publisher:     Some(vocabulary.publisher.clone()),
                    version:       Some(version.label.clone()),
                    license:       Some(vocabulary.license.clone()),
                    specification: Some(vocabulary.specification.clone()),
                })
            },
            Self::DeclaredVendored { vocabulary, upstream_spec, .. } => {
                Some(VendoredListing {
                    publisher:     vocabulary
                        .as_ref()
                        .map(|v| v.publisher.clone()),
                    version:       None,
                    license:       vocabulary
                        .as_ref()
                        .map(|v| v.license.clone()),
                    specification: upstream_spec.clone().or_else(|| {
                        vocabulary.as_ref().map(|v| v.specification.clone())
                    }),
                })
            },
            _ => None,
        }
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
