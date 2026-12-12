//! `pyproject.toml` `[project]` metadata (PEP 621), with Poetry's table as
//! the fallback.
use {
    crate::publication::core::repository::package::{
        CodePackage,
        Ecosystem,
        PackageName,
        PackageVersion,
        PythonMetadata,
        SpdxExpression,
        text,
        web_url,
        words,
    },
    anyhow::{Context, Result, ensure},
    serde::Deserialize,
    std::{collections::BTreeMap, path::Path},
};

#[derive(Deserialize)]
#[serde(untagged)]
enum License {
    Expression(String),
    Table { text: Option<String> },
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Project {
    name:            String,
    version:         Option<String>,
    description:     Option<String>,
    license:         Option<License>,
    requires_python: Option<String>,
    #[serde(default)]
    dependencies:    Vec<String>,
    #[serde(default)]
    scripts:         BTreeMap<String, String>,
    #[serde(default)]
    gui_scripts:     BTreeMap<String, String>,
    #[serde(default)]
    entry_points:    BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    keywords:        Vec<String>,
    #[serde(default)]
    classifiers:     Vec<String>,
    #[serde(default)]
    urls:            BTreeMap<String, String>, /* bounded: the manifest's
                                                * URL table. */
}

#[derive(Deserialize)]
struct Poetry {
    name:          Option<String>,
    version:       Option<String>,
    description:   Option<String>,
    license:       Option<String>,
    repository:    Option<String>,
    homepage:      Option<String>,
    documentation: Option<String>,
    #[serde(default)]
    keywords:      Vec<String>,
}

#[derive(Deserialize)]
struct Tool {
    poetry: Option<Poetry>,
    uv:     Option<Uv>,
}

#[derive(Deserialize)]
struct Uv {
    package: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Manifest {
    project:      Option<Project>,
    tool:         Option<Tool>,
    build_system: Option<toml::Table>,
}

impl Manifest {
    /// An unbuilt PEP 621 environment can have name/version metadata for uv
    /// without publishing any Python code. Require both MkDocs signals and
    /// keep manifests with explicit or filesystem evidence of a package.
    async fn mkdocs_environment(&self, directory: &Path) -> Result<bool> {
        let Some(project) = &self.project else {
            return Ok(false);
        };
        if self.build_system.is_some() ||
            self.tool.as_ref().is_some_and(|tool| {
                tool.poetry.is_some() ||
                    tool.uv.as_ref().and_then(|uv| uv.package) == Some(true)
            }) ||
            !project.scripts.is_empty() ||
            !project.gui_scripts.is_empty() ||
            !project.entry_points.is_empty() ||
            !project
                .dependencies
                .iter()
                .any(|requirement| mkdocs(requirement))
        {
            return Ok(false);
        }
        if !is_file(&directory.join("mkdocs.yml")).await? &&
            !is_file(&directory.join("mkdocs.yaml")).await?
        {
            return Ok(false);
        }
        if is_file(&directory.join("setup.py")).await? ||
            is_file(&directory.join("src/__init__.py")).await?
        {
            return Ok(false);
        }
        let module = project.name.replace(['-', '.'], "_");
        if module
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            for base in [directory.to_owned(), directory.join("src")] {
                if is_file(&base.join(&module).join("__init__.py")).await? ||
                    is_file(&base.join(format!("{module}.py"))).await?
                {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

async fn is_file(path: &Path) -> Result<bool> {
    match tokio::fs::symlink_metadata(path).await {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn mkdocs(requirement: &str) -> bool {
    let name = requirement
        .trim_start()
        .split(|c: char| {
            !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
        .next()
        .unwrap_or_default();
    let name = name.to_ascii_lowercase().replace(['_', '.'], "-");
    matches!(name.as_str(), "mkdocs" | "mkdocs-material")
}

pub(super) async fn package(
    root: &Path,
    text_: &str,
    manifest: &str,
) -> Result<Option<CodePackage>> {
    let parsed: Manifest =
        toml::from_str(text_).with_context(|| format!("parse {manifest}"))?;
    let directory =
        root.join(Path::new(manifest).parent().expect("manifest has a parent"));
    if parsed.mkdocs_environment(&directory).await? {
        return Ok(None);
    }
    // uv virtual projects use package metadata to manage an environment.
    let published = parsed
        .tool
        .as_ref()
        .and_then(|tool| tool.uv.as_ref())
        .and_then(|uv| uv.package) !=
        Some(false);
    if let Some(project) = parsed.project {
        let mut package = CodePackage::new(
            Ecosystem::PyPI,
            PackageName::try_new(&project.name)?,
            manifest.to_owned(),
        );
        package.published = published;
        ensure!(
            project.dependencies.len() <= 256 && project.scripts.len() <= 128,
            "Python package metadata exceeds the dependency or script budget \
             in {manifest}"
        );
        package.python = Some(PythonMetadata {
            requires_python: project.requires_python,
            dependencies:    project.dependencies,
            scripts:         project.scripts,
        });
        package.version = project
            .version
            .as_deref()
            .map(PackageVersion::try_new)
            .transpose()?;
        package.description = text(project.description.as_deref());
        package.license = match project.license {
            Some(License::Expression(value)) => {
                SpdxExpression::try_new(&value).ok()
            },
            Some(License::Table { text: Some(value) }) => {
                SpdxExpression::try_new(&value).ok()
            },
            _ => None,
        };
        let url = |names: &[&str]| {
            project.urls.iter().find_map(|(key, value)| {
                names
                    .iter()
                    .any(|name| key.eq_ignore_ascii_case(name))
                    .then(|| web_url(Some(value)))
                    .flatten()
            })
        };
        package.repository =
            url(&["repository", "source", "source code", "code"]);
        package.homepage = url(&["homepage", "home"]);
        package.documentation = url(&["documentation", "docs"]);
        package.keywords = words(project.keywords.iter().map(String::as_str));
        package.categories = words(
            project
                .classifiers
                .iter()
                .filter_map(|value| value.strip_prefix("Topic :: ")),
        );
        return Ok(Some(package));
    }
    let Some(poetry) = parsed.tool.and_then(|tool| tool.poetry) else {
        return Ok(None);
    };
    let Some(name) = poetry.name else {
        return Ok(None)
    };
    let mut package = CodePackage::new(
        Ecosystem::PyPI,
        PackageName::try_new(&name)?,
        manifest.to_owned(),
    );
    package.published = published;
    package.version = poetry
        .version
        .as_deref()
        .map(PackageVersion::try_new)
        .transpose()?;
    package.description = text(poetry.description.as_deref());
    package.license = poetry
        .license
        .as_deref()
        .and_then(|v| SpdxExpression::try_new(v).ok());
    package.repository = web_url(poetry.repository.as_deref());
    package.homepage = web_url(poetry.homepage.as_deref());
    package.documentation = web_url(poetry.documentation.as_deref());
    package.keywords = words(poetry.keywords.iter().map(String::as_str));
    Ok(Some(package))
}
