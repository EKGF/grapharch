//! Recognize conventional repository documents and public registry listings.
use {
    super::package::{Ecosystem, PackageName},
    std::path::Path,
    url::Url,
};

#[derive(Clone, Copy)]
pub(crate) enum Document {
    License,
    Contributing,
}

impl Document {
    pub(crate) fn at(path: &Path) -> Option<Self> {
        if path.components().count() != 1 {
            return None;
        }
        let name = path.file_name()?.to_str()?.to_ascii_uppercase();
        if name == "CONTRIBUTING.MD" {
            return Some(Self::Contributing);
        }
        let stem = name
            .strip_suffix(".MD")
            .or_else(|| name.strip_suffix(".TXT"))
            .unwrap_or(&name);
        ["LICENSE", "LICENCE", "COPYING"]
            .iter()
            .any(|base| {
                stem == *base ||
                    stem.strip_prefix(base).is_some_and(|suffix| {
                        suffix.len() > 1 &&
                            suffix.starts_with(['-', '_']) &&
                            suffix.bytes().all(|byte| {
                                byte.is_ascii_alphanumeric() ||
                                    b"-_".contains(&byte)
                            })
                    })
            })
            .then_some(Self::License)
    }

    pub(crate) fn term(self) -> &'static str {
        match self {
            Self::License => "RepositoryLicense",
            Self::Contributing => "ContributionGuide",
        }
    }
}

/// The canonical listing URL explicitly linked from a repository README.
pub(crate) fn listing(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    if !matches!(url.scheme(), "http" | "https") ||
        url.port().is_some() ||
        !url.username().is_empty() ||
        url.password().is_some()
    {
        return None;
    }
    let (ecosystem, name) = match url.host_str()? {
        "crates.io" => {
            (
                Ecosystem::Cargo,
                url.path().strip_prefix("/crates/")?,
            )
        },
        "pypi.org" => {
            (
                Ecosystem::PyPI,
                url.path().strip_prefix("/project/")?,
            )
        },
        "npmjs.com" | "www.npmjs.com" => {
            (
                Ecosystem::Npm,
                url.path().strip_prefix("/package/")?,
            )
        },
        _ => return None,
    };
    let name = name.strip_suffix('/').unwrap_or(name);
    if let Some((scope, package)) = name.split_once('/') &&
        (ecosystem != Ecosystem::Npm ||
            scope.strip_prefix('@').is_none_or(str::is_empty) ||
            package.is_empty() ||
            package.contains('/'))
    {
        return None;
    }
    if name.trim_matches(['.', '-', '_']).is_empty() {
        return None;
    }
    ecosystem.registry_page(&PackageName::try_new(name).ok()?)
}
