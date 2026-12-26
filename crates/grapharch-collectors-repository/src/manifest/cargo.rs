//! `Cargo.toml`, including workspace members and inherited fields.
use {
    super::cargo_lock::CargoLock,
    anyhow::{Context, Result, ensure},
    grapharch_core::repository::package::{
        CodePackage,
        Ecosystem,
        MAX_RUST_DEPENDENCIES,
        PackageName,
        PackageVersion,
        RustTarget,
        SpdxExpression,
        text,
        web_url,
        words,
    },
    serde::Deserialize,
    std::collections::BTreeMap,
};

/// A field written directly or as `field.workspace = true`.
#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum Inheritable<T> {
    Value(T),
    Workspace { workspace: bool },
}

impl<T: Clone> Inheritable<T> {
    fn resolve(&self, inherited: Option<&T>) -> Option<T> {
        match self {
            Self::Value(value) => Some(value.clone()),
            Self::Workspace { workspace: true } => inherited.cloned(),
            Self::Workspace { .. } => None,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
struct Fields {
    version:       Option<Inheritable<String>>,
    description:   Option<Inheritable<String>>,
    license:       Option<Inheritable<String>>,
    repository:    Option<Inheritable<String>>,
    homepage:      Option<Inheritable<String>>,
    documentation: Option<Inheritable<String>>,
    keywords:      Option<Inheritable<Vec<String>>>,
    categories:    Option<Inheritable<Vec<String>>>,
    publish:       Option<Inheritable<Publish>>,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum Publish {
    Flag(bool),
    Registries(Vec<String>),
}

#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "kebab-case")]
struct WorkspaceFields {
    version:       Option<String>,
    description:   Option<String>,
    license:       Option<String>,
    repository:    Option<String>,
    homepage:      Option<String>,
    documentation: Option<String>,
    keywords:      Option<Vec<String>>,
    categories:    Option<Vec<String>>,
    publish:       Option<Publish>,
}

#[derive(Deserialize)]
struct Package {
    name:     String,
    autolib:  Option<bool>,
    autobins: Option<bool>,
    #[serde(flatten)]
    fields:   Fields,
}

#[derive(Deserialize, Default, Clone)]
pub(super) struct Workspace {
    #[serde(default)]
    pub(super) members: Vec<String>,
    #[serde(default)]
    pub(super) exclude: Vec<String>,
    #[serde(default)]
    package:            WorkspaceFields,
    #[serde(default)]
    dependencies:       BTreeMap<String, Dependency>,
}

#[derive(Deserialize)]
struct Target {
    name: Option<String>,
    path: Option<String>,
}

/// One dependency, as far as it tells which crate it is.
#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum Dependency {
    /// The version alone.
    Version(#[allow(dead_code, reason = "tells it from a table")] String),
    Table {
        /// The crate, when the manifest gives it another name.
        package:   Option<String>,
        #[serde(default)]
        workspace: bool,
    },
}

impl Dependency {
    /// The crate that `name` stands for in a member of `workspace`.
    fn package<'a>(
        &'a self,
        name: &'a str,
        workspace: Option<&'a Workspace>,
    ) -> &'a str {
        match self {
            Self::Table { workspace: true, .. } => {
                match workspace.and_then(|root| root.dependencies.get(name)) {
                    Some(Self::Table { package: Some(package), .. }) => package,
                    _ => name,
                }
            },
            Self::Table { package: Some(package), .. } => package,
            _ => name,
        }
    }
}

/// The dependencies a manifest declares, by the name it gives them.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "kebab-case")]
struct Dependencies {
    dependencies:       BTreeMap<String, Dependency>,
    dev_dependencies:   BTreeMap<String, Dependency>,
    build_dependencies: BTreeMap<String, Dependency>,
}

impl Dependencies {
    fn all(self) -> impl Iterator<Item = (String, Dependency)> {
        self.dependencies
            .into_iter()
            .chain(self.dev_dependencies)
            .chain(self.build_dependencies)
    }
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(flatten)]
    dependencies: Dependencies,
    #[serde(default)]
    target:       BTreeMap<String, Dependencies>,
    package:      Option<Package>,
    workspace:    Option<Workspace>,
    lib:          Option<Target>,
    #[serde(default)]
    bin:          Vec<Target>,
}

/// One parsed `Cargo.toml`.
pub(super) struct CargoManifest {
    package:              Option<Package>,
    pub(super) workspace: Option<Workspace>,
    lib:                  Option<Target>,
    bins:                 Vec<Target>,
    dependencies:         BTreeMap<String, Dependency>, /* bounded: MAX_RUST_DEPENDENCIES. */
}

impl CargoManifest {
    pub(super) fn parse(text: &str, path: &str) -> Result<Self> {
        let manifest: Manifest =
            toml::from_str(text).with_context(|| format!("parse {path}"))?;
        Ok(Self {
            package:      manifest.package,
            workspace:    manifest.workspace,
            lib:          manifest.lib,
            bins:         manifest.bin,
            dependencies: manifest
                .target
                .into_values()
                .chain([manifest.dependencies])
                .flat_map(Dependencies::all)
                .take(MAX_RUST_DEPENDENCIES)
                .collect(),
        })
    }

    /// The declared package, with workspace-inherited fields resolved
    /// against the root's `[workspace.package]`.
    pub(super) fn package(
        &self,
        manifest: &str,
        root: Option<&Workspace>,
        lock: &CargoLock,
    ) -> Result<Option<CodePackage>> {
        let Some(package) = &self.package else {
            return Ok(None)
        };
        let workspace = root.or(self.workspace.as_ref());
        let inherited = workspace
            .map(|workspace| workspace.package.clone())
            .unwrap_or_default();
        let fields = &package.fields;
        let string = |field: &Option<Inheritable<String>>,
                      inherited: &Option<String>| {
            field
                .as_ref()
                .and_then(|field| field.resolve(inherited.as_ref()))
        };
        let mut result = CodePackage::new(
            Ecosystem::Cargo,
            PackageName::try_new(&package.name)?,
            manifest.to_owned(),
        );
        result.rust_targets = self.targets(package)?;
        result.rust_dependencies = self
            .dependencies
            .iter()
            .map(|(name, dependency)| {
                let documentation = lock.documentation(
                    &package.name,
                    dependency.package(name, workspace),
                );
                (name.replace('-', "_"), documentation)
            })
            .collect(); // bounded: MAX_RUST_DEPENDENCIES.
        result.version = string(&fields.version, &inherited.version)
            .map(|value| PackageVersion::try_new(&value))
            .transpose()?;
        result.description = text(
            string(&fields.description, &inherited.description).as_deref(),
        );
        result.license = string(&fields.license, &inherited.license)
            .map(|value| SpdxExpression::try_new(&value))
            .transpose()?;
        result.repository = web_url(
            string(&fields.repository, &inherited.repository).as_deref(),
        );
        result.homepage =
            web_url(string(&fields.homepage, &inherited.homepage).as_deref());
        result.documentation = web_url(
            string(&fields.documentation, &inherited.documentation).as_deref(),
        );
        let list = |field: &Option<Inheritable<Vec<String>>>,
                    inherited: &Option<Vec<String>>| {
            field
                .as_ref()
                .and_then(|field| field.resolve(inherited.as_ref()))
                .unwrap_or_default()
        };
        result.keywords = words(
            list(&fields.keywords, &inherited.keywords)
                .iter()
                .map(String::as_str),
        );
        result.categories = words(
            list(&fields.categories, &inherited.categories)
                .iter()
                .map(String::as_str),
        );
        result.published = !matches!(
            fields
                .publish
                .as_ref()
                .and_then(|field| field.resolve(inherited.publish.as_ref())),
            Some(Publish::Flag(false))
        ) && !matches!(
            fields
                .publish
                .as_ref()
                .and_then(|field| field.resolve(inherited.publish.as_ref())),
            Some(Publish::Registries(registries)) if registries.is_empty()
        );
        Ok(Some(result))
    }
}

impl CargoManifest {
    fn targets(&self, package: &Package) -> Result<Vec<RustTarget>> {
        ensure!(
            self.bins.len() <= 1024,
            "Cargo manifest exceeds 1024 explicit binaries"
        );
        let mut targets = Vec::new(); // bounded: at most 1024 explicit binaries and two defaults.
        if self.lib.is_some() || package.autolib != Some(false) {
            let lib = self.lib.as_ref();
            targets.push(RustTarget {
                declared: lib
                    .and_then(|target| target.name.clone())
                    .unwrap_or_else(|| package.name.clone()),
                name:     lib
                    .and_then(|target| target.name.clone())
                    .unwrap_or_else(|| package.name.replace('-', "_")),
                kind:     "library",
                paths:    vec![
                    lib.and_then(|target| target.path.clone())
                        .unwrap_or_else(|| "src/lib.rs".into()),
                ],
            });
        }
        if package.autobins != Some(false) &&
            !self.bins.iter().any(|target| {
                target.name.as_deref() == Some(&package.name) ||
                    target.path.as_deref() == Some("src/main.rs")
            })
        {
            targets.push(RustTarget {
                declared: package.name.clone(),
                name:     package.name.replace('-', "_"),
                kind:     "binary",
                paths:    vec!["src/main.rs".into()],
            });
        }
        for target in &self.bins {
            let name = target.name.as_deref().unwrap_or(&package.name);
            let paths = match &target.path {
                Some(path) => vec![path.clone()],
                None if name == package.name => {
                    vec![
                        "src/main.rs".into(),
                        format!("src/bin/{name}.rs"),
                        format!("src/bin/{name}/main.rs"),
                    ]
                },
                None => {
                    vec![
                        format!("src/bin/{name}.rs"),
                        format!("src/bin/{name}/main.rs"),
                    ]
                },
            };
            targets.push(RustTarget {
                declared: name.to_owned(),
                name: name.replace('-', "_"),
                kind: "binary",
                paths,
            });
        }
        Ok(targets)
    }
}
