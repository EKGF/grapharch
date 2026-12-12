//! `package.json`, including npm, Yarn and pnpm-style workspaces.
use {
    crate::publication::core::repository::package::{
        CodePackage,
        Ecosystem,
        MAX_NPM_BINS,
        PackageName,
        PackageVersion,
        SpdxExpression,
        text,
        web_url,
        words,
    },
    anyhow::{Context, Result},
    serde::Deserialize,
};

#[derive(Deserialize)]
#[serde(untagged)]
enum Repository {
    Url(String),
    Object { url: String },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Workspaces {
    Globs(Vec<String>),
    Object {
        #[serde(default)]
        packages: Vec<String>,
    },
}

/// `bin`: one executable named after the package, or a command map.
#[derive(Deserialize)]
#[serde(untagged)]
enum Bin {
    Path(String),
    Commands(std::collections::BTreeMap<String, String>),
}

/// Fields that give consumers something to install; a manifest with none of
/// them only configures repository tooling.
#[derive(Deserialize)]
struct EntryPoints {
    main:           Option<serde::de::IgnoredAny>,
    module:         Option<serde::de::IgnoredAny>,
    exports:        Option<serde::de::IgnoredAny>,
    types:          Option<serde::de::IgnoredAny>,
    typings:        Option<serde::de::IgnoredAny>,
    files:          Option<serde::de::IgnoredAny>,
    #[serde(rename = "publishConfig")]
    publish_config: Option<serde::de::IgnoredAny>,
}

impl EntryPoints {
    fn any(&self) -> bool {
        self.main.is_some() ||
            self.module.is_some() ||
            self.exports.is_some() ||
            self.types.is_some() ||
            self.typings.is_some() ||
            self.files.is_some() ||
            self.publish_config.is_some()
    }
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(flatten)]
    entry:       EntryPoints,
    bin:         Option<Bin>,
    name:        Option<String>,
    version:     Option<String>,
    description: Option<String>,
    license:     Option<String>,
    homepage:    Option<String>,
    repository:  Option<Repository>,
    #[serde(default)]
    keywords:    Vec<String>,
    #[serde(default)]
    private:     bool,
    workspaces:  Option<Workspaces>,
}

/// One parsed `package.json`.
pub(super) struct PackageJson {
    manifest:              Manifest,
    pub(super) workspaces: Vec<String>, // bounded: the manifest's globs.
}

impl PackageJson {
    pub(super) fn parse(text_: &str, path: &str) -> Result<Self> {
        let manifest: Manifest = serde_json::from_str(text_)
            .with_context(|| format!("parse {path}"))?;
        let workspaces = match &manifest.workspaces {
            Some(Workspaces::Globs(globs)) => globs.clone(),
            Some(Workspaces::Object { packages }) => packages.clone(),
            None => Vec::new(),
        };
        Ok(Self { manifest, workspaces })
    }

    pub(super) fn package(&self, path: &str) -> Result<Option<CodePackage>> {
        let manifest = &self.manifest;
        let Some(name) = &manifest.name else {
            return Ok(None)
        };
        let mut package = CodePackage::new(
            Ecosystem::Npm,
            PackageName::try_new(name)?,
            path.to_owned(),
        );
        package.version = manifest
            .version
            .as_deref()
            .map(PackageVersion::try_new)
            .transpose()?;
        package.description = text(manifest.description.as_deref());
        package.license = manifest
            .license
            .as_deref()
            .and_then(|value| SpdxExpression::try_new(value).ok());
        package.homepage = web_url(manifest.homepage.as_deref());
        package.repository = match &manifest.repository {
            Some(Repository::Url(url) | Repository::Object { url }) => {
                web_url(Some(url)).or_else(|| shorthand(url))
            },
            None => None,
        };
        package.keywords = words(manifest.keywords.iter().map(String::as_str));
        package.published = !manifest.private;
        package.installable = manifest.entry.any() || manifest.bin.is_some();
        package.npm_bins = match &manifest.bin {
            Some(Bin::Path(path)) => {
                let command = name.rsplit('/').next().unwrap_or(name);
                [(command.to_owned(), path.clone())].into()
            },
            Some(Bin::Commands(commands)) => commands.clone(),
            None => Default::default(),
        };
        anyhow::ensure!(
            package.npm_bins.len() <= MAX_NPM_BINS,
            "{path} declares more than {MAX_NPM_BINS} bin commands"
        );
        Ok(Some(package))
    }
}

/// npm's `github:owner/repo` and `owner/repo` repository shorthands.
fn shorthand(value: &str) -> Option<url::Url> {
    let path = value.strip_prefix("github:").unwrap_or(value);
    let (owner, repo) = path.split_once('/')?;
    (!owner.contains(':') && !repo.contains('/'))
        .then(|| {
            url::Url::parse(&format!(
                "https://github.com/{owner}/{}",
                repo.trim_end_matches(".git")
            ))
            .ok()
        })
        .flatten()
}
