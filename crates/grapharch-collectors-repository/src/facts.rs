//! Everything discovery learned about a repository, and the typed
//! diagnostics for what it could not learn.
use {
    super::{
        deliverable::Deliverables,
        forge_api::ForgeMetadata,
        git_facts::GitFacts,
        manifest::Manifests,
        profile::ProfileAudit,
        readme_summary::ReadmeSummary,
    },
    grapharch_core::{
        repository::{
            forge::{ForgeRepository, GitRef},
            package::{CodePackage, PackageVersion, SpdxExpression},
        },
        source_file::SourceRoot,
    },
    url::Url,
};

/// Why discovery fell back to less metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiagnosticCode {
    /// The forge API was unreachable, refused, or returned unusable data.
    ForgeUnavailable,
    /// Forge access was disabled for a reproducible build.
    ForgeOffline,
    /// A manifest could not be parsed.
    ManifestInvalid,
    /// The Git work tree could not be read.
    GitUnreadable,
    /// The README could not be read for a summary.
    ReadmeUnreadable,
    /// A CI workflow or POM could not be read, so its deliverables are
    /// unknown.
    DeliverableSourceInvalid,
    ProfileUnverified,
    ProfileMismatch,
}

impl DiagnosticCode {
    /// How serious the degradation is: forge access is informational, an
    /// unreadable source a warning.
    pub(crate) fn severity(self) -> grapharch_core::diagnostics::Severity {
        use grapharch_core::diagnostics::Severity;
        match self {
            Self::ForgeUnavailable | Self::ForgeOffline => Severity::Info,
            Self::ManifestInvalid |
            Self::GitUnreadable |
            Self::ReadmeUnreadable |
            Self::DeliverableSourceInvalid |
            Self::ProfileUnverified |
            Self::ProfileMismatch => Severity::Warning,
        }
    }

    /// How to remove the degradation.
    pub(crate) fn fix(self) -> &'static str {
        match self {
            Self::ForgeUnavailable => {
                "Check network access and the forge token, or build with \
                 --offline"
            },
            Self::ForgeOffline => "Build without --offline to read the forge",
            Self::ProfileUnverified => {
                "Check the profile declaration, policy, or available GitHub \
                 evidence"
            },
            Self::ProfileMismatch => {
                "Align GitHub settings with the declared repository profile"
            },
            Self::ManifestInvalid => "Fix the package manifest's syntax",
            Self::GitUnreadable => "Check that the Git repository is readable",
            Self::ReadmeUnreadable => "Check that the README is readable UTF-8",
            Self::DeliverableSourceInvalid => {
                "Fix the CI workflow or POM so its deliverables can be read"
            },
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ForgeUnavailable => "repository-forge-unavailable",
            Self::ForgeOffline => "repository-forge-offline",
            Self::ProfileUnverified => "repository-profile-unverified",
            Self::ProfileMismatch => "repository-profile-mismatch",
            Self::ManifestInvalid => "repository-manifest-invalid",
            Self::GitUnreadable => "repository-git-unreadable",
            Self::ReadmeUnreadable => "repository-readme-unreadable",
            Self::DeliverableSourceInvalid => {
                "repository-deliverable-source-invalid"
            },
        }
    }
}

/// A recorded degradation; it never fails the build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RepositoryDiagnostic {
    pub(crate) code:    DiagnosticCode,
    pub(crate) message: String,
}

/// Facts of one repository: Git, forge and manifests.
#[derive(Clone, Debug, Default)]
pub struct RepositoryFacts {
    pub git:                  Option<GitFacts>,
    pub forge:                Option<ForgeRepository>,
    pub(crate) metadata:      Option<ForgeMetadata>,
    pub(crate) manifests:     Manifests,
    /// The README's opening summary.
    pub(crate) readme:        Option<ReadmeSummary>,
    pub(crate) deliverables:  Deliverables,
    pub(crate) profile_audit: Option<ProfileAudit>,
    pub(crate) diagnostics:   Vec<RepositoryDiagnostic>, /* bounded: one per
                                                          * source. */
}

impl RepositoryFacts {
    pub(crate) fn primary(&self) -> Option<&CodePackage> {
        self.manifests.primary()
    }

    /// Whether a manifest names the project, which then outranks other titles.
    pub fn has_package(&self) -> bool { self.primary().is_some() }

    /// The project name: the primary package, else the forge repository.
    pub fn name(&self) -> Option<String> {
        self.primary()
            .map(|package| package.name.as_str().to_owned())
            .or_else(|| {
                self.forge.as_ref().map(|forge| forge.name().to_owned())
            })
    }

    /// The project description: the primary package's, else one shared by
    /// every workspace member, else the forge's, else the README summary.
    pub(crate) fn description(&self) -> Option<String> {
        self.primary()
            .and_then(|package| package.description.clone())
            .or_else(|| {
                self.manifests.common(|package| package.description.clone())
            })
            .or_else(|| {
                self.metadata.as_ref().and_then(|m| m.description.clone())
            })
            .or_else(|| {
                self.readme
                    .as_ref()
                    .map(|summary| summary.as_str().to_owned())
            })
    }

    /// The package version: the primary package's, else one shared by every
    /// workspace member, else that of the latest release tag at or before
    /// the checked-out commit. The forge's latest release is not used: it
    /// may postdate the commit being documented.
    pub(crate) fn version(&self) -> Option<PackageVersion> {
        self.primary()
            .and_then(|package| package.version.clone())
            .or_else(|| {
                self.manifests.common(|package| package.version.clone())
            })
            .or_else(|| {
                let tag = self.git.as_ref()?.latest_tag.as_ref()?;
                PackageVersion::try_new(&tag.version.to_string()).ok()
            })
    }

    pub(crate) fn license(&self) -> Option<SpdxExpression> {
        self.primary()
            .and_then(|package| package.license.clone())
            .or_else(|| {
                self.manifests.common(|package| package.license.clone())
            })
            .or_else(|| self.metadata.as_ref().and_then(ForgeMetadata::license))
    }

    pub(crate) fn homepage(&self) -> Option<Url> {
        self.primary()
            .and_then(|package| package.homepage.clone())
            .or_else(|| self.metadata.as_ref().and_then(|m| m.homepage.clone()))
    }

    /// The latest release's page and tag.
    pub(crate) fn release(&self) -> Option<(GitRef, Option<Url>)> {
        if let Some(release) = self.metadata.as_ref()?.latest_release.as_ref() &&
            let Some(tag) = release.tag()
        {
            let notes = release.notes.clone().or_else(|| {
                self.forge.as_ref().map(|forge| forge.release_url(&tag))
            });
            return Some((tag, notes));
        }
        None
    }

    /// Name the files in the diagnostics relative to `root`.
    pub(crate) fn name_within(&mut self, root: &SourceRoot) {
        for diagnostic in &mut self.diagnostics {
            diagnostic.message = root.relative(&diagnostic.message);
        }
    }

    pub(crate) fn record(&mut self, code: DiagnosticCode, message: String) {
        tracing::warn!(code = code.as_str(), "{message}");
        self.diagnostics
            .push(RepositoryDiagnostic { code, message });
    }
}
