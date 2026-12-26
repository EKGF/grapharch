//! The publication definitions a zero-configuration build reads: the
//! selected files, their specifications collected from the current commit,
//! and the facts that list them in the Specs chapter.
use {
    super::{
        super::overlay::SiteOverlay,
        build::SpecificationBuild,
        detect::DefinitionFiles,
        facts::SpecificationFacts,
        placement::{PlacedBuild, SPECS_FOLDER},
        project::DefinedProject,
        revision::ContentRevision,
        selection::DefinitionSelection,
    },
    crate::app::site_address::SettledAddress,
    anyhow::{Context, Result, ensure},
    grapharch_collectors_repository::EditionEvidence,
    grapharch_core::{
        page::slug,
        pdf_name::Edition,
        site_issue::SiteIssue,
        specs::EditionRoute,
    },
    oxrdf::NamedNode,
    std::path::Path,
};

/// Everything the selected definitions add to the website.
pub(in crate::app::quick_build) struct DefinedPublication {
    /// Every definitions file, which is configuration and never a page.
    pub(in crate::app::quick_build) files:     DefinitionFiles,
    /// Projects that are not built.
    // bounded: one per project.
    pub(in crate::app::quick_build) issues: Vec<SiteIssue>,
    /// Source-relative files the specifications collect; a generated
    /// specification of one of them is superseded by the declared one.
    // bounded: as above.
    pub(in crate::app::quick_build) collected: Vec<String>,
    // bounded: the selected projects.
    pub(in crate::app::quick_build) builds:    Vec<PlacedBuild>,
}

impl DefinedPublication {
    /// Detect, select and collect the repository's publication definitions.
    pub(in crate::app::quick_build) async fn read(
        root: &Path,
        files: DefinitionFiles,
        settings: Option<&SiteOverlay>,
        repository: Option<&str>,
        edition: &Edition,
        settled: &SettledAddress,
        network: &grapharch_core::network::Network,
    ) -> Result<Self> {
        let named = settings.map_or(&[][..], SiteOverlay::definitions);
        let files = files.naming(named);
        let mut issues = Vec::new();
        let mut projects = Vec::new();
        let selection =
            DefinitionSelection::choose(root, &files, named).await?;
        let competing = selection.competing();
        if !competing.is_empty() {
            issues.push(SiteIssue::CompetingProjects { files: competing });
        }
        for file in selection.files() {
            let declared = match DefinedProject::read(file).await {
                Ok(declared) => declared,
                Err(error) if named.is_empty() => {
                    issues.push(SiteIssue::UnreadableHints {
                        file:   file.file.name().to_owned(),
                        reason: format!("{error:#}"),
                    });
                    continue;
                },
                Err(error) => return Err(error),
            };
            for project in declared {
                // A file that the project's own definitions do not name may
                // be a copy of somebody else's.
                if project.needs_trust && named.is_empty() {
                    issues.push(SiteIssue::UnusableHint {
                        file:     project.relative.clone(),
                        property: "ga:collector".to_owned(),
                        reason:   format!(
                            "the specifications of {} are not built, because \
                             a collector reads from another address or runs a \
                             tool; name this file with ga:definitions in \
                             .grapharch/grapharch.ttl to allow that",
                            project.iri
                        ),
                    });
                    continue;
                }
                projects.push(project);
            }
        }
        let site = projects.iter().find(|project| project.site().is_some());
        let former = site
            .and_then(DefinedProject::site)
            .and_then(|site| site.former_address.clone());
        let address = settled
            .given()
            .or(settings.and_then(SiteOverlay::address))
            .or(former.as_ref())
            .or(settled.found())
            .map(AsRef::<url::Url>::as_ref);
        let mut builds: Vec<PlacedBuild> = Vec::new();
        for project in projects {
            if project.specifications().next().is_none() {
                continue;
            }
            let declared_slug =
                project.declared_slug().map(|slug| slug.as_str().to_owned());
            let name = project
                .title
                .clone()
                .or_else(|| repository.map(str::to_owned))
                .unwrap_or_else(|| {
                    project
                        .iri
                        .as_str()
                        .rsplit([':', '/', '#'])
                        .next()
                        .unwrap_or("")
                        .to_owned()
                });
            // The knowledge graph's slug wins; derive one only when none is
            // declared.
            let slug = declared_slug.unwrap_or_else(|| slug(&name));
            ensure!(
                !slug.is_empty() &&
                    !builds.iter().any(|placed| placed.slug == slug),
                "{} needs a distinct ga:slug or dct:title to name its folder \
                 beneath {SPECS_FOLDER}",
                project.iri
            );
            let published = match address {
                Some(address) => {
                    Some(address.join(&format!("{SPECS_FOLDER}{slug}/"))?)
                },
                None => None,
            };
            let declared: Vec<ContentRevision> =
                project.content_revisions()?.into_iter().cloned().collect(); // bounded: as above.
            ContentRevision::check_places(&declared, &slug)?;
            if declared.is_empty() {
                Self::release(&mut builds).await?;
                if let Some(build) = SpecificationBuild::collect(
                    root,
                    project,
                    None,
                    published.as_ref(),
                    edition,
                    network,
                )
                .await?
                {
                    builds.push(PlacedBuild::place(build, slug).await?);
                }
                continue;
            }
            let evidence = EditionEvidence::read(root).await;
            for version in declared {
                Self::release(&mut builds).await?;
                let controlling = match &version.definitions {
                    None => project.clone(),
                    Some(name) => {
                        Self::controlling(&files, name, &project).await?
                    },
                };
                let defined = project.at(&version, controlling);
                // Whatever is checked out, a version has its own edition.
                let edition =
                    evidence.edition_at(root, &version.reference).await;
                if let Some(build) = SpecificationBuild::collect(
                    root,
                    defined,
                    Some(version.clone()),
                    published
                        .as_ref()
                        .map(|address| {
                            address.join(&format!("{}/", version.slug()))
                        })
                        .transpose()?
                        .as_ref(),
                    &edition,
                    network,
                )
                .await?
                {
                    builds.push(PlacedBuild::place(build, slug.clone()).await?);
                }
            }
        }
        // The only specification stays in memory, beside the website.
        if builds.len() > 1 {
            Self::release(&mut builds).await?;
        }
        let collected: Vec<String> = builds
            .iter()
            .flat_map(|placed| placed.build.project.sources.iter().cloned())
            .collect(); // bounded: the selected projects' capped source paths.
        Ok(Self { files, issues, collected, builds })
    }

    /// `project` as the definitions file `name` declares it.
    async fn controlling(
        files: &DefinitionFiles,
        name: &str,
        project: &DefinedProject,
    ) -> Result<DefinedProject> {
        let file = files
            .iter()
            .find(|file| {
                file.relative == name && file.projects.contains(&project.iri)
            })
            .with_context(|| {
                format!(
                    "a ga:ContentRevision of {} names the definitions {name}, \
                     which is not a discovered RDF file that declares this \
                     project",
                    project.iri
                )
            })?;
        DefinedProject::read(file)
            .await?
            .into_iter()
            .find(|candidate| candidate.iri == project.iri)
            .context("the file declares the project")
    }

    /// Release the last build, the only one that is in memory.
    async fn release(builds: &mut [PlacedBuild]) -> Result<()> {
        match builds.last_mut() {
            Some(last) => last.release().await,
            None => Ok(()),
        }
    }

    /// Whether `relative` is a definitions file or specification content,
    /// neither of which is a website page or data artefact.
    pub(in crate::app::quick_build) fn claims(&self, path: &Path) -> bool {
        self.files.contains(path)
    }

    /// The facts that list the specifications in the Specs chapter.
    pub(in crate::app::quick_build) fn facts(
        &self,
        project: &NamedNode,
    ) -> Result<Option<SpecificationFacts>> {
        let facts = SpecificationFacts::of(project, &self.builds)?;
        Ok((!facts.is_empty()).then_some(facts))
    }

    /// Render every specification into the website `site`, whose
    /// title and `skin` the specification pages' site bar shows, under the
    /// policy of the website's `build`. Returns every specification's quality
    /// issues.
    pub(in crate::app::quick_build) async fn render(
        &self,
        site: &mut crate::registry::renderers::Publication,
        title: &str,
        skin: &grapharch_render_engine::SiteBarSkin,
        project: &NamedNode,
        build: &crate::registry::renderers::Publisher,
    ) -> Result<Vec<grapharch_core::diagnostics::Diagnostic>> {
        let landing =
            SpecificationFacts::of(project, &self.builds)?.has_landing();
        let mut issues = Vec::new(); // bounded: each publication's 1024-issue budget.
        for placed in &self.builds {
            let editions: Vec<(String, EditionRoute)> = self
                .builds
                .iter()
                .filter(|other| other.slug == placed.slug)
                .filter_map(|other| {
                    let title = other
                        .build
                        .version
                        .as_ref()
                        .map(|version| version.label.title.clone())?;
                    Some((title, other.edition()?.route.clone()))
                })
                .collect(); // bounded: the placed builds.
            issues.extend(
                placed
                    .render(site, title, landing, skin, &editions, build)
                    .await?,
            );
        }
        Ok(issues)
    }
}
