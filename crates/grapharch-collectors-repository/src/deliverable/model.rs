//! Typed facts of one deliverable and the evidence that it is published.
use {
    anyhow::{Result, ensure},
    grapharch_core::repository::package::{
        Ecosystem,
        PackageVersion,
        SpdxExpression,
    },
    url::Url,
};

/// What a deliverable is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DeliverableKind {
    Crate,
    NpmPackage,
    PythonDistribution,
    GoModule,
    MavenArtifact,
    Binary,
    ContainerImage,
    ReleaseAsset,
}

impl DeliverableKind {
    /// The kind a registry package of `ecosystem` is published as.
    pub(crate) fn of(ecosystem: Ecosystem) -> Self {
        match ecosystem {
            Ecosystem::Cargo => Self::Crate,
            Ecosystem::Npm => Self::NpmPackage,
            Ecosystem::PyPI => Self::PythonDistribution,
            Ecosystem::Go => Self::GoModule,
        }
    }

    /// Local name of the kind's individual in the GraphArch vocabulary.
    pub(crate) fn term(self) -> &'static str {
        match self {
            Self::Crate => "CrateDeliverable",
            Self::NpmPackage => "NpmPackageDeliverable",
            Self::PythonDistribution => "PythonDistributionDeliverable",
            Self::GoModule => "GoModuleDeliverable",
            Self::MavenArtifact => "MavenArtifactDeliverable",
            Self::Binary => "BinaryDeliverable",
            Self::ContainerImage => "ContainerImageDeliverable",
            Self::ReleaseAsset => "ReleaseAssetDeliverable",
        }
    }

    /// Whether the deliverable is something one runs: schema.org's
    /// `SoftwareApplication`.
    pub(crate) fn application(self) -> bool {
        matches!(self, Self::Binary | Self::ContainerImage)
    }
}

/// Where a deliverable is published.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Registry {
    CratesIo,
    Npm,
    PyPI,
    GoProxy,
    Maven,
    GitHubReleases,
    /// A container registry, by host name.
    Container(RegistryHost),
}

impl Registry {
    pub(crate) fn of(ecosystem: Ecosystem) -> Self {
        match ecosystem {
            Ecosystem::Cargo => Self::CratesIo,
            Ecosystem::Npm => Self::Npm,
            Ecosystem::PyPI => Self::PyPI,
            Ecosystem::Go => Self::GoProxy,
        }
    }

    pub(crate) fn label(&self) -> &str {
        match self {
            Self::CratesIo => "crates.io",
            Self::Npm => "npm",
            Self::PyPI => "PyPI",
            Self::GoProxy => "Go module proxy",
            Self::Maven => "Maven repository",
            Self::GitHubReleases => "GitHub Releases",
            Self::Container(host) => host.as_str(),
        }
    }
}

/// A container registry host such as `ghcr.io` or `docker.io`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RegistryHost(String);

impl RegistryHost {
    pub(crate) fn try_new(value: &str) -> Result<Self> {
        ensure!(
            !value.is_empty() &&
                value.len() <= 253 &&
                value.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || b".-:".contains(&byte)
                }),
            "invalid registry host {value:?}"
        );
        Ok(Self(value.to_ascii_lowercase()))
    }

    pub(crate) fn as_str(&self) -> &str { &self.0 }
}

/// A deliverable's published name: a package name, a command, an image
/// reference without tag, or a release-asset file pattern.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct DeliverableName(String);

impl DeliverableName {
    pub(crate) fn try_new(value: &str) -> Result<Self> {
        let value = value.trim();
        ensure!(
            !value.is_empty() &&
                value.len() <= 256 &&
                !value.chars().any(char::is_control) &&
                !value.contains("${{"),
            "invalid deliverable name {value:?}"
        );
        Ok(Self(value.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str { &self.0 }
}

/// A slash-separated path relative to the repository root that stays inside
/// it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RepositoryPath(String);

impl RepositoryPath {
    pub(crate) fn try_new(value: &str) -> Result<Self> {
        let value = value.trim().replace('\\', "/");
        let value = value
            .split('/')
            .filter(|part| *part != ".")
            .collect::<Vec<_>>()
            .join("/"); // bounded: one path.
        let value = value.trim_end_matches('/');
        ensure!(
            !value.is_empty() &&
                value.len() <= 1024 &&
                !value.starts_with('/') &&
                !value
                    .split('/')
                    .any(|part| part == ".." || part.is_empty()) &&
                !value.chars().any(char::is_control),
            "invalid repository path {value:?}"
        );
        Ok(Self(value.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str { &self.0 }

    /// `name` in this directory; `.` is the repository root.
    pub(crate) fn join(directory: Option<&Self>, name: &str) -> Result<Self> {
        match directory {
            Some(directory) => {
                Self::try_new(&format!("{}/{name}", directory.0))
            },
            None => Self::try_new(name),
        }
    }
}

/// The platform an executable runs on: schema.org's `runtimePlatform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Runtime {
    Native,
    NodeJs,
    Python,
}

impl Runtime {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Native => "Native",
            Self::NodeJs => "Node.js",
            Self::Python => "Python",
        }
    }
}

/// What a deliverable is built from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SourceModule {
    /// A source file or directory.
    Path(RepositoryPath),
    /// A Python module by qualified name, such as a console script's target.
    PythonModule(String),
}

impl SourceModule {
    pub(crate) fn python(target: &str) -> Option<Self> {
        let module = target.split(':').next()?.trim();
        (!module.is_empty() &&
            module.len() <= 256 &&
            module.split('.').all(|part| {
                !part.is_empty() &&
                    part.chars().all(|c| c.is_alphanumeric() || c == '_')
            }))
        .then(|| Self::PythonModule(module.to_owned()))
    }

    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Path(path) => path.as_str(),
            Self::PythonModule(module) => module,
        }
    }
}

/// Why GraphArch believes a deliverable exists: the file it read and what
/// it found there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Evidence {
    pub(crate) path:   RepositoryPath,
    pub(crate) detail: String,
}

impl Evidence {
    pub(crate) fn new(path: RepositoryPath, detail: impl Into<String>) -> Self {
        let detail: String = detail.into();
        Self { path, detail: detail.chars().take(512).collect() }
    }
}

/// Most evidence records kept per deliverable.
pub(crate) const MAX_EVIDENCE: usize = 16;
/// Most source modules kept per deliverable.
pub(crate) const MAX_SOURCES: usize = 16;

/// One thing the repository publishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Deliverable {
    pub(crate) kind:     DeliverableKind,
    pub(crate) name:     DeliverableName,
    pub(crate) registry: Option<Registry>,
    pub(crate) url:      Option<Url>,
    pub(crate) version:  Option<PackageVersion>,
    pub(crate) license:  Option<SpdxExpression>,
    /// Manifest path of the code package the deliverable is built from.
    pub(crate) package:  Option<String>,
    /// The runtime of an executable; distinguishes same-named commands.
    pub(crate) runtime:  Option<Runtime>,
    pub(crate) sources:  Vec<SourceModule>, // bounded: MAX_SOURCES.
    pub(crate) evidence: Vec<Evidence>,     // bounded: MAX_EVIDENCE.
    /// Whether a workflow step publishes this very package to its registry.
    pub(crate) released: bool,
}

impl Deliverable {
    pub(crate) fn new(
        kind: DeliverableKind,
        name: DeliverableName,
        evidence: Evidence,
    ) -> Self {
        Self {
            kind,
            name,
            registry: None,
            url: None,
            version: None,
            license: None,
            package: None,
            runtime: None,
            sources: Vec::new(),
            evidence: vec![evidence],
            released: false,
        }
    }

    /// Identity within one repository: kind, name and runtime.
    pub(crate) fn key(&self) -> (DeliverableKind, String, Option<Runtime>) {
        (
            self.kind,
            self.name.as_str().to_owned(),
            self.runtime,
        )
    }

    /// The registry page of a package a workflow publishes.
    pub(crate) fn published_listing(&self) -> Option<&Url> {
        self.url.as_ref().filter(|_| self.released)
    }

    /// Whether the repository's root manifest declares the deliverable.
    pub(crate) fn at_root(&self) -> bool {
        self.package
            .as_deref()
            .is_some_and(|manifest| !manifest.contains('/'))
    }

    pub(crate) fn add_source(&mut self, source: SourceModule) {
        if self.sources.len() < MAX_SOURCES && !self.sources.contains(&source) {
            self.sources.push(source);
        }
    }

    pub(crate) fn add_evidence(&mut self, evidence: Evidence) {
        if self.evidence.len() < MAX_EVIDENCE &&
            !self.evidence.contains(&evidence)
        {
            self.evidence.push(evidence);
        }
    }

    /// Fold another observation of the same deliverable into this one.
    pub(crate) fn merge(&mut self, other: Self) {
        self.registry = self.registry.take().or(other.registry);
        self.url = self.url.take().or(other.url);
        self.version = self.version.take().or(other.version);
        self.license = self.license.take().or(other.license);
        self.package = self.package.take().or(other.package);
        self.released |= other.released;
        for source in other.sources {
            self.add_source(source);
        }
        for evidence in other.evidence {
            self.add_evidence(evidence);
        }
    }
}
