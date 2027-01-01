//! What is wrong with the packaging of a use case, reported without failing
//! the build.
use {
    grapharch_core::{
        diagnostics::{Diagnostic, Severity, SourceLocation},
        package::{MAX_PACKAGE_BYTES, Packaging},
    },
    oxrdf::NamedNode,
};

/// Why a use case cannot be packaged with its parent as it says.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Contradiction {
    /// It is a root, which has no parent.
    Root,
    /// It names several parents, so none includes it.
    SeveralParents,
    /// The stereotype of this parent includes no parts.
    ParentIncludesNoParts(NamedNode),
}

/// Whose stereotypes disagree about a rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum RuleOf {
    /// Those of this parent, about whether it can include parts.
    Parent(NamedNode),
    /// Those of the use case itself, about its default packaging.
    Itself,
}

/// One problem with the packaging of a use case.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Finding {
    /// It says it is packaged with its parent, and no parent can include
    /// it.
    Contradiction { stated: Packaging, why: Contradiction },
    /// Its packaging is not a single one of the three ways.
    InvalidPackaging,
    /// It states no packaging and its stereotype has no default.
    Undecided,
    /// The nearest values of a rule of its stereotypes differ.
    RulesDisagree(RuleOf),
    /// It is packaged with a parent that no collected file defines.
    ParentElsewhere { parent: NamedNode, packaging: Packaging },
    /// Its files have more bytes than one package may have.
    TooLarge { bytes: u64 },
    /// The repository states more about its use cases than is read.
    NotDecided { limit: usize },
}

impl Finding {
    /// The stable code of the issue.
    pub(super) const fn code(&self) -> &'static str {
        match self {
            Self::Contradiction { .. } => "use-case-packaging-contradiction",
            Self::InvalidPackaging => "use-case-packaging-invalid",
            Self::Undecided => "use-case-packaging-undecided",
            Self::RulesDisagree(_) => "use-case-stereotype-rules-disagree",
            Self::ParentElsewhere { .. } => "use-case-part-parent-elsewhere",
            Self::TooLarge { .. } => "use-case-package-too-large",
            Self::NotDecided { .. } => "use-case-packages-not-decided",
        }
    }

    const fn severity(&self) -> Severity {
        match self {
            Self::Undecided => Severity::Info,
            Self::ParentElsewhere { .. } | Self::NotDecided { .. } => {
                Severity::Error
            },
            _ => Severity::Warning,
        }
    }

    fn message(&self, about: &NamedNode) -> String {
        let about = about.as_str();
        match self {
            Self::Contradiction { stated, why } => {
                let why = match why {
                    Contradiction::Root => {
                        "it is a root, which has no parent".to_owned()
                    },
                    Contradiction::SeveralParents => {
                        "it names several parents".to_owned()
                    },
                    Contradiction::ParentIncludesNoParts(parent) => {
                        format!(
                            "the stereotype of its parent {} includes no parts",
                            parent.as_str()
                        )
                    },
                };
                format!(
                    "use case {about} says it is packaged {}, but {why}; it \
                     is packaged alone",
                    stated.name()
                )
            },
            Self::InvalidPackaging => {
                format!(
                    "use case {about} does not state one of the three ways of \
                     packaging; it is packaged alone"
                )
            },
            Self::Undecided => {
                format!(
                    "use case {about} states no packaging and its stereotype \
                     has no default packaging; it is packaged alone"
                )
            },
            Self::RulesDisagree(RuleOf::Parent(parent)) => {
                format!(
                    "the stereotypes of {}, the parent of use case {about}, \
                     do not agree whether it can include parts; it includes \
                     none",
                    parent.as_str()
                )
            },
            Self::RulesDisagree(RuleOf::Itself) => {
                format!(
                    "the stereotypes of use case {about} do not agree about \
                     its default packaging; it is packaged alone"
                )
            },
            Self::ParentElsewhere { parent, packaging } => {
                format!(
                    "use case {about} is packaged {}, but no collected file \
                     defines its parent {}: an included part must be in the \
                     repository of its parent; it is packaged alone",
                    packaging.name(),
                    parent.as_str()
                )
            },
            Self::TooLarge { bytes } => {
                format!(
                    "the files of the package of use case {about} have \
                     {bytes} bytes, more than the {} MiB of one package; the \
                     package is not built",
                    MAX_PACKAGE_BYTES / (1024 * 1024)
                )
            },
            Self::NotDecided { limit } => {
                format!(
                    "the use cases state more than the {limit} facts that \
                     decide their packages; no package is decided"
                )
            },
        }
    }

    const fn suggestion(&self) -> &'static str {
        match self {
            Self::Contradiction { .. } => {
                "State use-case:packaging use-case:PackagingAlone, or move the \
                 use case under one parent whose stereotype can include parts"
            },
            Self::InvalidPackaging => {
                "State one use-case:packaging: PackagingWithParentOnly, \
                 PackagingWithParentAndAlone or PackagingAlone"
            },
            Self::Undecided => {
                "State use-case:packaging on the use case, or \
                 use-case:defaultPackaging on its stereotype"
            },
            Self::RulesDisagree(_) => {
                "State use-case:canIncludeParts and use-case:defaultPackaging \
                 on the stereotype itself"
            },
            Self::ParentElsewhere { .. } => {
                "Collect the file that defines the parent, or state \
                 use-case:packaging use-case:PackagingAlone"
            },
            Self::TooLarge { .. } => {
                "Package a part alone, or move large files out of the \
                 directory of the use case"
            },
            Self::NotDecided { .. } => {
                "Publish the use cases from several repositories"
            },
        }
    }

    /// The issue about `about`, in the source `file` when one file has it.
    pub(super) fn diagnostic(
        &self,
        about: &NamedNode,
        file: Option<&str>,
    ) -> Diagnostic {
        let issue = Diagnostic::new(
            self.severity(),
            self.code(),
            self.message(about),
            about.as_str(),
        )
        .suggest(self.suggestion());
        match file {
            Some(file) => issue.at(SourceLocation::file(file)),
            None => issue,
        }
    }
}
