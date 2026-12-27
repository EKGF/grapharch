//! Collect the specification targets of a defined project from the current
//! commit, with the pipeline its definitions are written for.
use {
    super::{
        held::HeldDataset,
        places::TargetPlace,
        project::{DefinedProject, DefinedTarget, Pipeline},
        revision::ContentRevision,
    },
    crate::app::{
        ontology_family::{FamilySource, collect_discovered_from},
        revision_build::{
            RevisionInputs,
            {self},
        },
    },
    anyhow::{Context, Result, ensure},
    grapharch_collectors_git::git::{
        CommittedDefinitions,
        RepositoryScan,
        {self},
    },
    grapharch_core::{
        dataset::Dataset,
        definitions::Renderer,
        pdf_name::Edition,
        publication_url::PublicationUrl,
        resolved_plan::ResolvedPlan,
    },
    std::path::Path,
};

/// The collected specifications of one defined project, ready to render.
pub(in crate::app::quick_build) struct SpecificationBuild {
    pub(in crate::app::quick_build) project: DefinedProject,
    /// The configured version this build renders; `None` for the current
    /// commit.
    pub(in crate::app::quick_build) version: Option<ContentRevision>,
    /// The edition of the content, which names its PDFs.
    pub(in crate::app::quick_build) edition: Edition,
    pub(in crate::app::quick_build) dataset: HeldDataset,
    // bounded: the project's capped targets.
    pub(in crate::app::quick_build) plans:   Vec<ResolvedPlan>,
}

/// How the website publishes the edition that is collected.
#[derive(Clone, Copy)]
pub(super) struct PublishedEdition<'a> {
    /// The folder of each target.
    pub(super) places:  &'a [TargetPlace],
    /// Where the website is published, which an exact-revision build needs to
    /// derive the version of each target from its place.
    pub(super) site:    Option<&'a url::Url>,
    /// The edition of the content, which names its PDFs.
    pub(super) edition: &'a Edition,
}

/// A revision at the exact commit that its reference names now.
pub(super) struct PinnedRevision {
    revision: ContentRevision,
    content:  RepositoryScan,
}

impl PinnedRevision {
    pub(super) async fn read(
        root: &Path,
        project: &DefinedProject,
        revision: ContentRevision,
        network: &grapharch_core::network::Network,
    ) -> Result<Self> {
        let content = git::referenced_commit(
            network,
            root,
            project.iri.as_str(),
            revision.reference(),
            &grapharch_core::remote_image::user_cache()?.join("git"),
        )
        .await?;
        Ok(Self { revision, content })
    }
}

impl SpecificationBuild {
    /// Collect every target of `project` except the website the zero-
    /// configuration site replaces.
    pub(super) async fn collect(
        root: &Path,
        project: DefinedProject,
        version: Option<PinnedRevision>,
        published: PublishedEdition<'_>,
        network: &grapharch_core::network::Network,
    ) -> Result<Option<Self>> {
        let replaced = project.site().map(|site| site.iri.clone());
        let selected: Vec<&DefinedTarget> = project
            .targets
            .iter()
            .filter(|target| Some(&target.iri) != replaced.as_ref())
            .collect(); // bounded: the project's capped targets.
        if !selected
            .iter()
            .any(|target| target.renderer != Renderer::Website)
        {
            return Ok(None);
        }
        let targets: Vec<oxrdf::NamedNode> =
            selected.iter().map(|target| target.iri.clone()).collect(); // bounded: as above.
        let (dataset, plans) = match project.pipeline {
            Pipeline::Configured => {
                Self::configured(
                    root,
                    &project,
                    version.as_ref(),
                    targets,
                    published,
                    network,
                )
                .await?
            },
            Pipeline::Family => {
                ensure!(
                    version.is_none(),
                    "{} is built from its family hints; configured versions \
                     need definitions that name their collectors",
                    project.relative
                );
                let source =
                    if async_fs_io::try_exists(root.join(".git")).await? {
                        FamilySource::LocalRepository(root)
                    } else {
                        FamilySource::Directory(root)
                    };
                let built = Box::pin(collect_discovered_from(
                    Dataset::memory()?.with_network(network.clone()),
                    source,
                    Some(Path::new(&project.relative)),
                    &git::TargetSelection::targets(targets)?,
                    4,
                ))
                .await
                .with_context(|| {
                    format!("build the specifications of {}", project.relative)
                })?;
                (built.dataset, built.plans)
            },
        };
        Ok(Some(Self {
            project,
            version: version.map(|version| version.revision),
            edition: published.edition.clone(),
            dataset: HeldDataset::Memory(dataset),
            plans,
        }))
    }

    async fn configured(
        root: &Path,
        project: &DefinedProject,
        version: Option<&PinnedRevision>,
        targets: Vec<oxrdf::NamedNode>,
        published: PublishedEdition<'_>,
        network: &grapharch_core::network::Network,
    ) -> Result<(Dataset, Vec<ResolvedPlan>)> {
        let site = published.site.with_context(|| {
            format!(
                "{} builds {} from its configured collectors, which needs the \
                 address the website is published at: give --site-url, or \
                 state ga:publicationUrl on the ga:SiteOverlay or on the \
                 website target it is published in",
                project.relative, project.iri
            )
        })?;
        let current = || git::current_commit(root, project.iri.as_str());
        let content = match version {
            None => current().await?,
            Some(version) => version.content.clone(),
        };
        // Definitions always come from the current commit, which controls
        // every version's build.
        let commit = current().await?.commit;
        let definitions = CommittedDefinitions::checkout(
            &project.definitions,
            &commit,
            project.iri.as_str(),
        )
        .await
        .with_context(|| {
            format!(
                "the specification is built from the current commit, so {} \
                 must be committed unchanged",
                project.relative
            )
        })?;
        ensure!(
            site.path().ends_with('/'),
            "the website address {site} must be a directory URL"
        );
        Box::pin(revision_build::collect(RevisionInputs {
            content,
            definitions,
            project: project.iri.clone(),
            targets: revision_build::TargetSelection::targets(targets)?,
            publication_url: PublicationUrl::try_new(site.as_str())?,
            places: published
                .places
                .iter()
                .map(|place| place.address(site))
                .collect::<Result<_>>()?, // bounded: the capped targets.
            edition: Some(published.edition.clone()),
            network: network.clone(),
        }))
        .await
        .with_context(|| {
            format!("build the specifications of {}", project.relative)
        })
    }
}
