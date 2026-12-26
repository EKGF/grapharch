//! `Cargo.lock`: the version of every crate a workspace is built with.
use {
    anyhow::{Context, Result},
    serde::Deserialize,
    url::Url,
};

/// The sources that hold what docs.rs documents.
const CRATES_IO: [&str; 2] = [
    "registry+https://github.com/rust-lang/crates.io-index",
    "sparse+https://index.crates.io/",
];

#[derive(Deserialize)]
struct LockedPackage {
    name:         String,
    version:      String,
    source:       Option<String>,
    /// Each a name, followed by a version if several are locked.
    #[serde(default)]
    dependencies: Vec<String>, // bounded: the lockfile's size.
}

/// One parsed `Cargo.lock`.
#[derive(Deserialize, Default)]
pub(super) struct CargoLock {
    #[serde(default, rename = "package")]
    packages: Vec<LockedPackage>, // bounded: the lockfile's size.
}

impl CargoLock {
    pub(super) fn parse(text: &str) -> Result<Self> {
        toml::from_str(text).context("parse Cargo.lock")
    }

    /// Where docs.rs documents the version of the crate `dependency` that the
    /// package `dependent` of this workspace is built with. There is none for
    /// a crate from elsewhere, or when several versions are possible.
    pub(super) fn documentation(
        &self,
        dependent: &str,
        dependency: &str,
    ) -> Option<Url> {
        let dependent = self.packages.iter().find(|package| {
            package.source.is_none() && package.name == dependent
        })?;
        let mut versions = dependent.dependencies.iter().filter_map(|locked| {
            let mut words = locked.split(' ');
            (words.next() == Some(dependency)).then(|| words.next())
        });
        let version = versions.next()?;
        if versions.next().is_some() {
            return None
        }
        let mut found = self.packages.iter().filter(|package| {
            package.name == dependency &&
                version.is_none_or(|version| package.version == version)
        });
        let package = found.next()?;
        if found.next().is_some() ||
            !package
                .source
                .as_deref()
                .is_some_and(|source| CRATES_IO.contains(&source))
        {
            return None
        }
        let mut url = Url::parse("https://docs.rs/").ok()?;
        url.path_segments_mut().ok()?.pop_if_empty().extend([
            package.name.as_str(),
            &package.version,
            &package.name.replace('-', "_"),
            "",
        ]);
        Some(url)
    }
}
