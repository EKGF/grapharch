//! The publication definitions a zero-configuration build reads: the
//! selected files, their specifications collected from the current commit,
//! and the facts that list them in the Specs section.
use {
    super::{
        build::SpecificationBuild,
        detect::DefinitionFiles,
        facts::SpecificationFacts,
        placement::{PlacedBuild, SPECS_FOLDER},
        project::DefinedProject,
        selection::DefinitionSelection,
        version::VersionDeclaration,
    },
    crate::publication::{collect::page::slug, document::specs::EditionRoute},
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    std::path::{Path, PathBuf},
};

/// Everything the selected definitions add to the website.
pub(in crate::publication::quick_build) struct DefinedPublication {
    /// Every definitions file, which is configuration and never a page.
    pub(in crate::publication::quick_build) files:     DefinitionFiles,
    /// The title of the project whose website the generated site stands for.
    pub(in crate::publication::quick_build) title:     Option<String>,
    /// The project website's profile, which refines the generated site, and
    /// the definitions file declaring it.
    pub(in crate::publication::quick_build) profile:
        Option<(NamedNode, PathBuf)>,
    /// Source-relative files the specifications collect, whose home is the
    /// specification rather than a website page.
    // bounded: the selected projects' capped source paths.
    pub(in crate::publication::quick_build) sources: Vec<String>,
    /// Source-relative files the specifications collect; a generated
    /// specification of one of them is superseded by the declared one.
    // bounded: as above.
    pub(in crate::publication::quick_build) collected: Vec<String>,
    // bounded: the selected projects.
    pub(in crate::publication::quick_build) builds:    Vec<PlacedBuild>,
}

impl DefinedPublication {
    /// Detect, select and collect the repository's publication definitions.
    pub(in crate::publication::quick_build) async fn read(
        root: &Path,
        files: &[PathBuf],
        named: &[String],
        versions: &[VersionDeclaration],
        repository: Option<&str>,
    ) -> Result<Self> {
        let files = DefinitionFiles::detect(root, files).await?;
        let mut projects = Vec::new();
        for file in DefinitionSelection::choose(&files, named)?.files() {
            projects.extend(DefinedProject::read(file).await?);
        }
        let site = projects.iter().find(|project| project.site().is_some());
        let address = site.and_then(|site| site.site()?.address.clone());
        let title = site.and_then(|site| site.title.clone());
        let profile = site.and_then(|site| {
            Some((
                site.site()?.profile.clone()?,
                site.definitions.clone(),
            ))
        });
        let sources: Vec<String> = projects
            .iter()
            .flat_map(|project| project.fragments.iter().cloned())
            .collect(); // bounded: as above.
        let mut builds: Vec<PlacedBuild> = Vec::new();
        for project in projects {
            if project.specifications().next().is_none() {
                continue;
            }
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
            let slug = slug(&name);
            ensure!(
                versions.iter().all(|version| {
                    files
                        .iter()
                        .any(|file| file.relative == version.definitions)
                }),
                "a ga:SpecificationVersion names definitions that are not a \
                 discovered publication definitions file"
            );
            ensure!(
                !slug.is_empty() &&
                    !builds.iter().any(|placed| placed.slug == slug),
                "{} needs a distinct dct:title to name its folder beneath \
                 {SPECS_FOLDER}",
                project.iri
            );
            let published = match &address {
                Some(address) => {
                    Some(address.join(&format!("{SPECS_FOLDER}{slug}/"))?)
                },
                None => None,
            };
            let declared: Vec<&VersionDeclaration> = versions
                .iter()
                .filter(|version| {
                    files.iter().any(|file| {
                        file.relative == version.definitions &&
                            file.projects.contains(&project.iri)
                    })
                })
                .collect(); // bounded: the overlay's capped versions.
            if declared.is_empty() {
                if let Some(build) = SpecificationBuild::collect(
                    root,
                    project,
                    None,
                    published.as_ref(),
                )
                .await?
                {
                    builds.push(PlacedBuild::place(build, slug).await?);
                }
                continue;
            }
            for version in declared {
                // A version's own definitions declare the targets it builds.
                let file = files
                    .iter()
                    .find(|file| file.relative == version.definitions)
                    .expect("declared versions name discovered definitions");
                let defined = DefinedProject::read(file)
                    .await?
                    .into_iter()
                    .find(|candidate| candidate.iri == project.iri)
                    .expect(
                        "declared versions' definitions declare the project",
                    );
                if let Some(build) = SpecificationBuild::collect(
                    root,
                    defined,
                    Some(version.clone()),
                    published.as_ref(),
                )
                .await?
                {
                    builds.push(PlacedBuild::place(build, slug.clone()).await?);
                }
            }
        }
        let collected: Vec<String> = builds
            .iter()
            .flat_map(|placed| placed.build.project.sources.iter().cloned())
            .collect(); // bounded: the selected projects' capped source paths.
        Ok(Self { files, title, profile, sources, collected, builds })
    }

    /// Whether `relative` is a definitions file or specification content,
    /// neither of which is a website page or data artefact.
    pub(in crate::publication::quick_build) fn claims(
        &self,
        root: &Path,
        path: &Path,
    ) -> bool {
        // Authored Markdown a specification collects is its content; RDF
        // and other data keep their one home in Data.
        self.files.contains(path) ||
            path.extension().is_some_and(|extension| extension == "md") &&
                path.strip_prefix(root)
                    .ok()
                    .and_then(Path::to_str)
                    .is_some_and(|relative| {
                        self.sources.iter().any(|source| source == relative)
                    })
    }

    /// The facts that list the specifications in the Specs section.
    pub(in crate::publication::quick_build) async fn facts(
        &self,
        project: &NamedNode,
    ) -> Result<Option<SpecificationFacts>> {
        let facts = SpecificationFacts::of(project, &self.builds).await?;
        Ok((!facts.is_empty()).then_some(facts))
    }

    /// Render every specification into the website directory `site`, whose
    /// title the specification pages' site bar shows.
    pub(in crate::publication::quick_build) async fn render(
        &self,
        site: &Path,
        title: &str,
        project: &NamedNode,
    ) -> Result<()> {
        let landing = SpecificationFacts::of(project, &self.builds)
            .await?
            .has_landing();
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
            placed.render(site, title, landing, &editions).await?;
        }
        Ok(())
    }
}
