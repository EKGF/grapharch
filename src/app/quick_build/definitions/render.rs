//! Render the placed specification builds into the website directory, each
//! target from its own pinned plan, so a specification keeps its own look.
use {
    super::{named_images::NamedImages, placement::PlacedBuild},
    crate::{
        app::graph_placement::GraphPlacement,
        registry::renderers::{Publication, PublishOutcome, Publisher},
    },
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::{specs::EditionRoute, stable_route::PdfRoute},
    grapharch_planner::outputs::PublishedTarget,
    grapharch_render_engine::{SiteBar, SiteBarSkin, SiteBarVersion},
};

/// One file of a published target.
pub(super) struct PublishedFile {
    /// Its path in the target's own publication.
    pub(super) path: String,
    /// Its path in the website.
    pub(super) file: String,
}

/// What rendering an edition published.
pub(super) struct RenderedEdition {
    // bounded: each target's 1024-issue budget.
    pub(super) issues:  Vec<grapharch_core::diagnostics::Diagnostic>,
    /// The files of each placed target, in its order, and then the images
    /// with a name of their own.
    // bounded: the targets' artifact budgets.
    pub(super) targets: Vec<Vec<PublishedFile>>,
}

impl PlacedBuild {
    /// The targets as published within `site`. The PDF of the specification
    /// edition goes to `pdf/`; see [`Self::render`].
    pub(in crate::app::quick_build) async fn outputs(
        &self,
        site: &PublishedTarget,
    ) -> Result<Vec<PublishedTarget>> {
        let dataset = self.build.dataset.open().await?;
        let own = self.edition().map(|edition| &edition.route);
        let mut targets = Vec::new(); // bounded: the placed targets.
        for placed in &self.targets {
            let target = PublishedTarget::of_plan(&dataset, &placed.plan)
                .await?
                .at(site.directory().within(placed.route.as_str())?)
                .with_aliases(
                    self.alias_folders(placed)
                        .iter()
                        .map(|folder| {
                            if folder.is_empty() {
                                Ok(site.directory().clone())
                            } else {
                                site.directory().within(folder)
                            }
                        })
                        .collect::<Result<_>>()?, // bounded: the aliases.
                );
            targets.push(
                if Some(&placed.route) == own {
                    target.with_pdf_at(
                        site.directory().within(self.pdf_route().as_str())?,
                    )
                } else {
                    target
                },
            );
        }
        Ok(targets)
    }

    /// Render every target into a staging root beside the website, then move
    /// each target's output to its website folder. Specification pages carry
    /// the website's bar in its `skin`: its `title`, and a link back to the
    /// Specs landing page when the section has one, else to the home page. The
    /// policy and the PDF rendering are those of the website's `build`; the
    /// edition is that of the specification's own content.
    pub(super) async fn render(
        &self,
        website: &mut Publication,
        title: &str,
        landing: Option<&str>,
        skin: &SiteBarSkin,
        editions: &[(String, EditionRoute)],
        build: &Publisher,
    ) -> Result<RenderedEdition> {
        let mut issues = Vec::new(); // bounded: each target's 1024-issue budget.
        let mut targets = Vec::new(); // bounded: the targets' artifact budgets.
        let own = self.edition().map(|edition| edition.route.clone());
        let site = website.directory.clone();
        let parent = site
            .parent()
            .context("the website directory has a parent")?;
        let staging = tempfile::Builder::new()
            .prefix(".grapharch-specs-")
            .tempdir_in(parent)?;
        let pdf = self.pdf_route();
        let dataset = self.build.dataset.open().await?;
        for placed in &self.targets {
            let up = "../".repeat(placed.route.as_str().matches('/').count());
            let edition = Some(&placed.route) == own.as_ref();
            let publisher = Publisher::new(dataset.clone())
                .with_edition(self.build.edition.clone())
                .with_policy(build.policy)
                .with_pdfs(build.pdfs)
                .with_site_bar(SiteBar {
                    site:      title.to_owned(),
                    site_root: up.clone(),
                    skin:      skin.clone(),
                    specs:     format!(
                        "{up}{}index.html",
                        landing.unwrap_or_default()
                    ),
                    versions:  editions
                        .iter()
                        .map(|(title, route)| {
                            SiteBarVersion {
                                title:   title.clone(),
                                href:    format!(
                                    "{up}{}index.html",
                                    route.as_str()
                                ),
                                current: Some(route) == own.as_ref(),
                            }
                        })
                        .collect(), // bounded: the specification's editions.
                });
            // The edition's PDF goes to pdf/<slug>[-<version>].pdf.
            let publisher = if edition {
                publisher.with_pdf_link(pdf.href(&up))
            } else {
                publisher
            };
            let PublishOutcome::Published(mut publication) =
                publisher.render(&placed.plan, staging.path()).await?
            else {
                bail!("specification publication was superseded")
            };
            GraphPlacement::publish_declared(&dataset, &mut publication)
                .await?;
            issues.extend(publication.manifest.diagnostics.iter().cloned());
            let companion = edition
                .then(|| {
                    publication
                        .manifest
                        .files
                        .iter()
                        .find(|file| file.ends_with(".pdf"))
                        .cloned()
                })
                .flatten();
            let output = staging.path().join(&placed.target.destination);
            let route = placed.route.as_str().trim_end_matches('/');
            let mut files: Vec<String> = publication
                .manifest
                .files
                .iter()
                .filter(|file| Some(*file) != companion.as_ref())
                .map(|file| format!("{route}/{file}"))
                .collect(); // bounded: the target's artifact budget.
            if async_fs_io::try_exists(output.join("manifest.yaml")).await? {
                files.push(format!("{route}/manifest.yaml"));
            }
            if companion.is_some() {
                files.push(pdf.as_str().to_owned());
            }
            targets.push(
                publication
                    .manifest
                    .files
                    .iter()
                    .map(|path| {
                        PublishedFile {
                            path: path.clone(),
                            file: if Some(path) == companion.as_ref() {
                                pdf.as_str().to_owned()
                            } else {
                                format!("{route}/{path}")
                            },
                        }
                    })
                    .collect(), // bounded: the target's artifact budget.
            );
            website.adopt(files).await?;
            let destination = site.join(route);
            if let Some(folder) = destination.parent() {
                async_fs_io::ensure_dir(folder).await?;
            }
            // Targets may share a destination folder, such as two PDFs.
            if async_fs_io::try_exists(&destination).await? {
                let mut entries =
                    async_fs_io::DirectoryReader::open(&output).await?;
                while let Some(entry) = entries.next().await? {
                    let moved = destination.join(entry.name());
                    ensure!(
                        !async_fs_io::try_exists(&moved).await?,
                        "{} would replace {} in the website",
                        placed.target.iri,
                        moved.display()
                    );
                    async_fs_io::rename(entry.path().to_owned(), moved).await?;
                }
            } else {
                async_fs_io::rename(&output, &destination)
                    .await
                    .with_context(|| {
                        format!(
                            "move {} to {}",
                            output.display(),
                            destination.display()
                        )
                    })?;
            }
            if let Some(file) = companion {
                let target = site.join(pdf.as_str());
                if let Some(folder) = target.parent() {
                    async_fs_io::ensure_dir(folder).await?;
                }
                ensure!(
                    !async_fs_io::try_exists(&target).await?,
                    "{} would replace {} in the website",
                    placed.target.iri,
                    target.display()
                );
                async_fs_io::rename(destination.join(&file), &target)
                    .await
                    .with_context(|| {
                        format!("move {file} to {}", target.display())
                    })?;
            }
        }
        if let Some(folder) = own {
            let images = NamedImages::read(self).await?.into_files();
            let named: Vec<PublishedFile> = images
                .keys()
                .map(|path| {
                    PublishedFile {
                        path: path.clone(),
                        file: format!("{}{path}", folder.as_str()),
                    }
                })
                .collect(); // bounded: the named images' budget.
            website
                .adopt(named.iter().map(|image| image.file.clone()))
                .await?;
            for (image, bytes) in named.iter().zip(images.values()) {
                let path = site.join(&image.file);
                ensure!(
                    !async_fs_io::try_exists(&path).await?,
                    "ga:routeAlias gives an image the address {}, but the \
                     website publishes a file there",
                    image.file
                );
                let parent = path.parent().context("a file has a folder")?;
                async_fs_io::ensure_dir(parent).await?;
                async_fs_io::write_bytes(&path, bytes).await?;
            }
            targets.push(named);
        }
        Ok(RenderedEdition { issues, targets })
    }

    /// The site route of the specification's PDF edition.
    fn pdf_route(&self) -> PdfRoute {
        let version = self.build.version.as_ref().map(|version| version.slug());
        PdfRoute::new(&self.slug, version.as_deref())
    }
}
