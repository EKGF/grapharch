//! The publication definitions a zero-configuration build reads: the
//! selected files, their specifications collected from the current commit,
//! and the facts that list them in the Specs chapter.
use {
    super::{
        super::overlay::SiteOverlay,
        aliases::EditionAliases,
        build::{PinnedRevision, PublishedEdition, SpecificationBuild},
        detect::DefinitionFiles,
        facts::SpecificationFacts,
        placement::{PlacedBuild, PlacedTarget, SPECS_FOLDER},
        places::{EditionPlaces, TargetPlace},
        previews::{
            ContentRepository,
            FailedPreview,
            PullRequestPreviews,
            RevisionReport,
        },
        project::DefinedProject,
        revision::ContentRevision,
        selection::DefinitionSelection,
    },
    crate::app::site_address::SettledAddress,
    anyhow::{Context, Result, bail, ensure},
    grapharch_collectors_repository::EditionEvidence,
    grapharch_core::{
        build_policy::Verdict,
        network::NetworkError,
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
    /// What is wrong with how the project website states its address, and
    /// projects that are not built.
    // bounded: one per project, and per property that states an address
    // wrongly.
    pub(in crate::app::quick_build) issues: Vec<SiteIssue>,
    /// Source-relative files the specifications collect; a generated
    /// specification of one of them is superseded by the declared one.
    // bounded: as above.
    pub(in crate::app::quick_build) collected: Vec<String>,
    // bounded: the selected projects.
    pub(in crate::app::quick_build) builds:    Vec<PlacedBuild>,
    pub(in crate::app::quick_build) report:    RevisionReport,
}

impl DefinedPublication {
    /// Select and collect the repository's publication definitions in
    /// `files`, of which the project's own name the files `named`.
    pub(in crate::app::quick_build) async fn read(
        root: &Path,
        files: DefinitionFiles,
        named: &[String],
        settings: Option<&SiteOverlay>,
        repository: ContentRepository<'_>,
        edition: &Edition,
        settled: &SettledAddress,
    ) -> Result<Self> {
        let network = repository.network;
        let mut report = RevisionReport::default();
        let mut previews = PullRequestPreviews::new(repository);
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
        issues.extend(
            projects
                .iter()
                .find_map(DefinedProject::site)
                .into_iter()
                .flat_map(|site| site.misplaced.iter().cloned()),
        );
        let address = settled
            .used()
            .or(settings.and_then(SiteOverlay::address))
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
                .or_else(|| repository.name.map(str::to_owned))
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
            let revisions = project.content_revisions()?;
            let declared = if revisions.pull_requests {
                previews.beside(revisions.declared, &mut report).await
            } else {
                revisions.declared
            };
            let places =
                EditionPlaces::of(&project, &slug, &declared, address)?;
            if declared.is_empty() {
                Self::release(&mut builds).await?;
                let folder = places.route(None)?;
                let placed = Self::edition(
                    root,
                    project,
                    None,
                    (&slug, &folder),
                    address,
                    edition,
                    network,
                )
                .await?;
                builds.extend(placed);
                continue;
            }
            let evidence = EditionEvidence::read(root).await;
            for version in declared {
                Self::release(&mut builds).await?;
                let folder = places.route(Some(&version))?;
                let pinned = match PinnedRevision::read(
                    root,
                    &project,
                    version.clone(),
                    network,
                )
                .await
                {
                    Ok(pinned) => pinned,
                    Err(error) => {
                        report.miss(folder.as_str().to_owned(), &error);
                        continue;
                    },
                };
                let controlling = match &version.definitions {
                    None => project.clone(),
                    Some(name) => {
                        Self::controlling(&files, name, &project).await?
                    },
                };
                // Whatever is checked out, a version has its own edition.
                let edition = match version.pull_request() {
                    Some(_) => Edition::parse(&version.slug())?,
                    None => {
                        evidence.edition_at(root, version.reference()).await
                    },
                };
                let placed = Self::edition(
                    root,
                    project.at(&version, controlling),
                    Some(pinned),
                    (&slug, &folder),
                    address,
                    &edition,
                    network,
                )
                .await;
                match (placed, version.pull_request()) {
                    (Ok(placed), _) => builds.extend(placed),
                    (Err(error), Some(number))
                        if NetworkError::of(&error).is_none() =>
                    {
                        report.omit(number, &format!("{error:#}"));
                    },
                    (Err(error), Some(_)) => {
                        report.miss(folder.as_str().to_owned(), &error);
                    },
                    (Err(error), None) => return Err(error),
                }
            }
        }
        // The only specification stays in memory, beside the website.
        if builds.len() > 1 {
            Self::release(&mut builds).await?;
        }
        Self::check_places(&builds)?;
        let collected: Vec<String> = builds
            .iter()
            .flat_map(|placed| placed.build.project.sources.iter().cloned())
            .collect(); // bounded: the selected projects' capped source paths.
        Ok(Self { files, issues, collected, builds, report })
    }

    /// Collect one edition of the specification `slug`, which is published
    /// at `folder` of the website at `site`.
    async fn edition(
        root: &Path,
        project: DefinedProject,
        revision: Option<PinnedRevision>,
        (slug, folder): (&str, &EditionRoute),
        site: Option<&url::Url>,
        edition: &Edition,
        network: &grapharch_core::network::Network,
    ) -> Result<Option<PlacedBuild>> {
        let places = TargetPlace::all(&project, folder, revision.is_some())?;
        let build = SpecificationBuild::collect(
            root,
            project,
            revision,
            PublishedEdition { places: &places, site, edition },
            network,
        )
        .await?;
        Ok(match build {
            Some(build) => {
                Some(PlacedBuild::place(build, slug.to_owned(), &places).await?)
            },
            None => None,
        })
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

    /// Two specifications need different folders.
    fn check_places(builds: &[PlacedBuild]) -> Result<()> {
        let mut taken: Vec<&PlacedTarget> = Vec::new(); // bounded: the placed builds.
        for placed in builds {
            let Some(edition) = placed.edition() else {
                continue
            };
            if let Some(other) =
                taken.iter().find(|other| other.route == edition.route)
            {
                bail!(
                    "{} and {} would both be published at {}",
                    other.target.iri,
                    edition.target.iri,
                    edition.route.as_str()
                )
            }
            taken.push(edition);
        }
        Ok(())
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
        let landing = SpecificationFacts::of(project, &self.builds)?.landing();
        let mut aliases = EditionAliases::default();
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
            let rendered = placed
                .render(site, title, landing, skin, &editions, build)
                .await;
            let preview = placed
                .build
                .version
                .as_ref()
                .and_then(ContentRevision::pull_request);
            let rendered = match preview {
                None => rendered?,
                Some(number) => {
                    rendered
                        .and_then(|rendered| {
                            // A preview never fails the versions beside it.
                            let verdict =
                                build.policy.verdict(&rendered.issues);
                            ensure!(
                                !matches!(verdict, Verdict::Failed { .. }),
                                verdict.summary(None)
                            );
                            Ok(rendered)
                        })
                        .context(FailedPreview { number })?
                },
            };
            aliases.add(placed, &rendered.targets)?;
            issues.extend(rendered.issues);
        }
        aliases.write(site).await?;
        Ok(issues)
    }
}
