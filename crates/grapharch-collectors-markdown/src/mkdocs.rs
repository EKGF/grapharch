//! Bounded, non-executing import of source-owned MkDocs instructions.
mod block_text;
mod config;
mod extensions;
mod ignored_docs;
mod mapping;
mod material;
pub mod metadata;
mod navigation;
mod paths;
mod plantuml_hint;
mod plugins;
mod presentation;
mod refinement;
mod site_presentation;
mod warning;
mod yaml_tags;
use {
    crate::import_refinement::{
        ImportRefinement,
        ImportStream,
        ImportedWebsite,
    },
    anyhow::{Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        diagnostics::{Diagnostic, Severity},
        namespace::term,
        quality_result::QualityResult,
        source_discovery::exclusions::{EntryKind, SourceExclusions},
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
};

pub struct MkDocs {
    pub project: NamedNode,
    pub target:  NamedNode,
    pub profile: NamedNode,
    root:        PathBuf,
    path:        PathBuf,
    source:      NamedNode,
    refinement:  ImportRefinement,
}
impl MkDocs {
    /// The project of the configuration that `source` identifies.
    pub fn project_for_source(source: &NamedNode) -> NamedNode {
        identity("mkdocs-project", &[source.as_str()])
    }

    /// Import the configuration at `path`, whose identity is `source`
    /// wherever it is read.
    pub async fn new(
        root: &Path,
        path: &Path,
        source: impl Into<NamedNode>,
    ) -> Result<Self> {
        let source = source.into();
        ensure!(
            async_fs_io::symlink_metadata(path).await?.is_file(),
            "MkDocs configuration must be a regular file"
        );
        let project = Self::project_for_source(&source);
        Ok(Self {
            target: identity("mkdocs-target", &[project.as_str()]),
            profile: identity("mkdocs-profile", &[project.as_str()]),
            project,
            root: root.to_owned(),
            path: path.to_owned(),
            source,
            refinement: ImportRefinement::default(),
        })
    }
}
#[async_trait]
impl Collector for MkDocs {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: "urn:grapharch:mkdocs-configuration",
            source:    self.source.as_str(),
            describes: Described::File(self.path.clone().into()),
        })
    }

    fn role(&self) -> grapharch_core::SourceRole {
        grapharch_core::SourceRole::Definition
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let mut stream = ImportStream {
            stream,
            website: ImportedWebsite {
                project: &self.project,
                target:  &self.target,
                profile: &self.profile,
            },
            refinement: &self.refinement,
        };
        let stream = &mut stream;
        let body = Self::read(&self.path).await?;
        let mut config = config::Config::parse(&body)?;
        let docs = grapharch_core::source_discovery::discovery::directory(
            &self.root,
            &config.docs,
        )
        .await?;
        ensure!(
            docs != self.root,
            "MkDocs docs_dir must be a child directory of the project"
        );
        let profile = self.profile.clone();
        let scope = identity("mkdocs-scope", &[self.project.as_str()]);
        let source = self.source.clone();
        for quad in [
            q(&self.project, "type", term("Project")),
            title(&self.project, &config.title),
            q(&self.project, "contentSource", lit(&config.docs)),
            q(&self.project, "target", self.target.clone()),
            q(&self.target, "type", term("Target")),
            q(&self.target, "scope", scope.clone()),
            q(&self.target, "profile", profile.clone()),
            q(
                &self.target,
                "renderer",
                grapharch_core::definitions::Renderer::Website.iri(),
            ),
            q(&self.target, "destination", lit("site")),
            q(&scope, "type", term("Scope")),
            q(&profile, "type", term("Profile")),
            q(&profile, "layout", lit("documentation")),
            q(&source, "sourceMarkup", lit(&body)),
            q(
                &source,
                "contentDigest",
                lit(&hex::encode(Sha256::digest(body.as_bytes()))),
            ),
            Quad::new(
                self.project.clone(),
                NamedNode::new_unchecked(
                    "http://www.w3.org/ns/prov#wasDerivedFrom",
                ),
                source.clone(),
                GraphName::DefaultGraph,
            ),
        ] {
            stream.write(quad).await?;
        }
        site_presentation::SitePresentation {
            config:  &config,
            project: &self.project,
            profile: &profile,
        }
        .write(stream)
        .await?;
        for root in &config.hints.roots {
            if grapharch_core::source_discovery::discovery::directory(
                &self.root, root,
            )
            .await
            .is_err()
            {
                config.warnings.push(warning::ImportWarning::not_used(
                    format!(
                        "pymdownx.snippets.base_path: {root} is not a \
                         directory of the project"
                    ),
                ));
                continue;
            }
            stream
                .write(q(&self.project, "includeRoot", lit(root)))
                .await?;
        }
        for requested in &config.hints.dictionaries {
            let path = match paths::appended_source(
                &self.root,
                &config.hints.roots,
                requested,
            )
            .await
            {
                Ok(path) => path,
                Err(error) => {
                    config.warnings.push(warning::ImportWarning::not_used(
                        format!("pymdownx.snippets.auto_append: {error:#}"),
                    ));
                    continue;
                },
            };
            let source = self.root.join(&path);
            if source.starts_with(&docs) {
                stream
                    .write(q(
                        &self.project,
                        "excludeSourcePath",
                        lit(&grapharch_core::page::source_path(
                            &docs, &source,
                        )?),
                    ))
                    .await?;
            }
            let collector = identity("mkdocs-abbreviations", &[
                self.project.as_str(),
                &path,
            ]);
            for quad in [
                q(&self.project, "collector", collector.clone()),
                q(&collector, "type", term("CollectorUse")),
                q(
                    &collector,
                    "collectorType",
                    term("AbbreviationFileCollector"),
                ),
                q(&collector, "source", lit(&path)),
            ] {
                stream.write(quad).await?;
            }
        }
        if let Some(value) = config.site_url {
            let mut url = url::Url::parse(&value)?;
            ensure!(
                matches!(url.scheme(), "http" | "https") &&
                    url.host_str().is_some() &&
                    url.username().is_empty() &&
                    url.password().is_none() &&
                    url.query().is_none() &&
                    url.fragment().is_none(),
                "site_url must be an absolute HTTP(S) directory URL without \
                 credentials/query/fragment"
            );
            if !url.path().ends_with('/') {
                url.set_path(&format!("{}/", url.path()));
            }
            stream
                .write(q(
                    &self.target,
                    "publicationUrl",
                    NamedNode::new(url.as_str())?,
                ))
                .await?;
        }
        if let Some(value) = config.description {
            stream
                .write(Quad::new(
                    self.project.clone(),
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/description",
                    ),
                    lit(&value),
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        if let Some(value) = config.repository {
            let url = url::Url::parse(&value)?;
            ensure!(
                matches!(url.scheme(), "http" | "https"),
                "repo_url must use HTTP(S)"
            );
            stream
                .write(q(
                    &self.project,
                    "repository",
                    NamedNode::new(value)?,
                ))
                .await?;
        }
        for pattern in &config.hints.exclude_patterns {
            stream
                .write(q(
                    &self.project,
                    "excludeSourcePattern",
                    lit(pattern),
                ))
                .await?;
        }
        if let Some(hint) = &config.hints.plantuml {
            // The remaining budget leaves room for the dictionary and
            // navigation collectors within the 32 configured sources.
            let sources = match hint.files(&self.root, 24).await {
                Ok(sources) => sources,
                Err(error) => {
                    config.warnings.push(warning::ImportWarning::not_used(
                        format!("build_plantuml: {error:#}"),
                    ));
                    Vec::new()
                },
            };
            for source in sources {
                let Some(output) = hint.destination(&source) else {
                    continue
                };
                let (source, output) =
                    (path_text(&source)?, path_text(&output)?);
                let collector = identity("mkdocs-plantuml", &[
                    self.project.as_str(),
                    &source,
                ]);
                for quad in [
                    q(&self.project, "collector", collector.clone()),
                    q(&collector, "type", term("CollectorUse")),
                    q(
                        &collector,
                        "collectorType",
                        term("PlantUmlFileCollector"),
                    ),
                    q(&collector, "source", lit(&source)),
                    q(&collector, "destination", lit(&output)),
                ] {
                    stream.write(quad).await?;
                }
                if let Some(theme) = hint.theme() {
                    let dark = plantuml_hint::PlantUmlHint::dark_destination(
                        Path::new(&output),
                    )
                    .ok_or_else(|| {
                        anyhow::anyhow!("PlantUML output has no name")
                    })?;
                    for quad in [
                        q(
                            &collector,
                            "darkDestination",
                            lit(&path_text(&dark)?),
                        ),
                        q(
                            &collector,
                            "lightThemeInclude",
                            lit(&path_text(&theme.light)?),
                        ),
                        q(
                            &collector,
                            "darkThemeInclude",
                            lit(&path_text(&theme.dark)?),
                        ),
                    ] {
                        stream.write(quad).await?;
                    }
                }
            }
        }
        for warning in config.warnings {
            let code = warning.code.as_str();
            let warning = warning.message;
            let diagnostic = identity("mkdocs-import-diagnostic", &[
                self.source.as_str(),
                &warning,
                &body,
            ]);
            let issue = Diagnostic::new(
                Severity::Warning,
                code,
                warning,
                source.as_str(),
            );
            for quad in QualityResult::contributed(&source, diagnostic, &issue)?
            {
                stream.write(quad).await?;
            }
        }
        let mut left_out = SourceExclusions::default();
        for pattern in &config.hints.exclude_patterns {
            left_out =
                left_out.and(SourceExclusions::of_pattern(&docs, pattern)?);
        }
        let nav = config.nav.and_then(|nav| {
            navigation::without_excluded(nav, &docs, &|page| {
                self.refinement.excludes(page) ||
                    left_out.excludes(page, EntryKind::File)
            })
        });
        if self.refinement.replaces(&term("navigation")) {
            // A hint has the whole navigation.
        } else if let Some(nav) = nav {
            navigation::write(stream, &profile, &docs, &nav).await?;
        } else {
            let collector = identity("mkdocs-directory-navigation", &[self
                .project
                .as_str()]);
            for quad in [
                q(&self.project, "collector", collector.clone()),
                q(&collector, "type", term("CollectorUse")),
                q(
                    &collector,
                    "collectorType",
                    term("DocumentationNavigationCollector"),
                ),
                q(&collector, "source", lit(&config.docs)),
                q(&collector, "navigationProfile", profile),
            ] {
                stream.write(quad).await?;
            }
        }
        Ok(self.refinement.revision(format!(
            "mkdocs-v2:{}",
            hex::encode(Sha256::digest(body.as_bytes()))
        )))
    }
}
fn path_text(path: &Path) -> Result<String> {
    let parts = path
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| anyhow::anyhow!("diagram path must be UTF-8"))?;
    Ok(parts.join("/"))
}
fn lit(value: &str) -> Literal { Literal::new_simple_literal(value) }
fn q(subject: &NamedNode, predicate: &str, value: impl Into<Term>) -> Quad {
    Quad::new(
        subject.clone(),
        if predicate == "type" {
            NamedNode::new_unchecked(grapharch_core::namespace::RDF_TYPE)
        } else {
            term(predicate)
        },
        value,
        GraphName::DefaultGraph,
    )
}
fn title(subject: &NamedNode, value: &str) -> Quad {
    Quad::new(
        subject.clone(),
        NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
        lit(value),
        GraphName::DefaultGraph,
    )
}

pub(crate) fn validate_yaml_syntax(body: &str) -> Result<()> {
    config::reject_tags(body)
}
