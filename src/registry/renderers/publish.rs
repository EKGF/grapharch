//! Promote one arranged generation: the renderer suite writes the stage, then
//! the shared style, PDF edition and manifest complete it.
use {
    super::{
        Publication,
        PublishOutcome,
        Publisher,
        pdf_limit::PdfLimit,
        suite::RendererSuite,
    },
    anyhow::{Result, ensure},
    grapharch_render_engine::{
        files::{
            Ticket,
            {self},
        },
        model::Plan,
        staging::Staging,
    },
    grapharch_renderers_bookshelf::shelf as bookshelf,
    grapharch_renderers_html as html,
    grapharch_renderers_pdf as pdf,
    grapharch_renderers_specification as specification,
    grapharch_renderers_website as website,
    std::path::PathBuf,
};

impl Publisher {
    pub async fn publish(
        &self,
        plan: &mut Plan,
        destination: PathBuf,
        ticket: Ticket,
        job: &str,
    ) -> Result<PublishOutcome> {
        if !files::register(
            destination.clone(),
            ticket.clone(),
            self.claim.clone(),
            self.coordination.clone(),
            plan.targets.nested().to_vec(),
        )
        .await?
        {
            return Ok(PublishOutcome::Superseded);
        }
        let first = Box::pin(self.generation(
            plan,
            destination.clone(),
            ticket.clone(),
            job,
        ))
        .await;
        let limit = match first {
            Err(error) => PdfLimit::caused(error)?,
            published => return published,
        };
        // The pages link the PDF they cannot have, so they are written again
        // without it.
        let issue = limit.issue(plan.target.as_str());
        plan.quality
            .push(self.policy.admit(plan.issue_severities.apply(issue))?);
        plan.companion_pdf = false;
        plan.pdf_file = None;
        plan.pdf_copy = None;
        plan.pdf_link = None;
        Box::pin(self.generation(plan, destination, ticket, job)).await
    }

    /// Write one generation to a stage and promote it.
    async fn generation(
        &self,
        plan: &mut Plan,
        destination: PathBuf,
        ticket: Ticket,
        job: &str,
    ) -> Result<PublishOutcome> {
        let stage = Staging::new(&destination).await?;
        let suite = RendererSuite::of(plan.renderer);
        let result = async {
            let image_files = if suite == RendererSuite::Website {
                    Vec::new()
                } else {
                    plan.images.write(plan, &stage.path).await?
                };
            let cover_logo = if matches!(
                plan.renderer.as_str(),
                "typst" | "specification" | "bookshelf"
            ) {
                let theme = pdf::theme(plan).await?;
                pdf::write_logo(plan, &theme, &stage.path).await?
            } else {
                None
            };
            let website_files = if suite == RendererSuite::Website {
                    Some(website::write(plan, &stage.path).await?)
                } else {
                    None
                };
            let page_files = if suite == RendererSuite::SpecificationPages {
                Some(specification::pages::write(plan, &stage.path).await?)
            } else {
                None
            };
            let book_files = if suite == RendererSuite::Bookshelf {
                    Some(
                        Box::pin(bookshelf::write(
                            plan,
                            &stage.path,
                            &destination,
                            self.policy,
                            self.book_executable.as_deref(),
                            self.book_jobs,
                        ))
                        .await?,
                    )
                } else {
                    None
                };
            // Every issue of this publication: those recorded in the plan and
            // those the renderer found.
            let mut document_files = Vec::new();
            let mut diagnostics = plan.quality.clone();
            if let Some((_, rendered)) = &book_files {
                diagnostics.extend(rendered.iter().cloned());
            } else if let Some((_, rendered)) = &page_files {
                diagnostics.extend(rendered.iter().cloned());
            } else if let Some((_, catalog)) = &website_files {
                diagnostics.extend(catalog.issues()?);
            } else {
                let (rendered, files) =
                    RendererSuite::write_document(plan, &stage.path).await?;
                document_files = files;
                diagnostics.extend(
                    rendered
                        .into_iter()
                        .filter(|issue| !plan.quality.contains(issue)),
                );
            }
            // Every issue carries the severity its code is declared with.
            let diagnostics: Vec<_> = diagnostics
                .into_iter()
                .map(|issue| plan.issue_severities.apply(issue))
                .collect();
            if plan.is_html() {
                let style = if matches!(
                    plan.renderer.as_str(),
                    "specification" | "specification-pages" | "bookshelf"
                ) {
                    specification::STYLE
                } else {
                    html::STYLE
                };
                let keywords = plan
                    .conformance
                    .css(
                        plan,
                        grapharch_core::theme_builtin::Builtin::Specification,
                    )
                    .await?;
                async_fs_io::write_bytes(
                    stage.path.join("style.css"),
                    (format!(
                        "{style}\n{}\n{}\n{}\n{keywords}",
                        const_format::concatcp!(
                            grapharch_render_engine::shared_assets::CALLOUTS_CSS,
                            grapharch_render_engine::shared_assets::DIAGRAMS_CSS,
                            grapharch_render_engine::shared_assets::INLINE_CODE_CSS
                        ),
                        grapharch_render_engine::shared_assets::PROVENANCE_CSS,
                        if suite == RendererSuite::Bookshelf {
                            grapharch_render_engine::shared_assets::BOOKSHELF_CSS
                        } else {
                            ""
                        }
                    ))
                    .as_ref(),
                )
                .await?;
            }
            if let Some(name) = &plan.pdf_file {
                let pdf = if let Some((_, catalog)) = &website_files {
                    ensure!(
                        !async_fs_io::try_exists(stage.path.join(name)).await?,
                        "website PDF route conflicts with a published \
                         resource: {name}"
                    );
                    self.compile_website_pdf(plan, catalog, &stage.path).await?
                } else {
                    self.compile(&stage.path).await?
                };
                for name in [name].into_iter().chain(&plan.pdf_copy) {
                    async_fs_io::write_bytes(
                        stage.path.join(name),
                        pdf.as_ref(),
                    )
                    .await?;
                }
            }
            let mut manifest = plan.manifest(job);
            let mut later_links = None;
            if let Some((files, catalog)) = website_files {
                later_links = catalog.later_links;
                manifest.files = files;
                manifest.files.extend(plan.pdf_file.iter().cloned());
                manifest.files.extend(plan.pdf_copy.iter().cloned());
            }
            if let Some((files, _)) = page_files {
                manifest.files = files;
            }
            if let Some((files, _)) = book_files {
                manifest.files = files;
                manifest.books =
                    bookshelf::manifest_books(plan, &stage.path).await?;
            }
            manifest.files.extend(document_files);
            manifest.files.extend(image_files);
            manifest.files.extend(cover_logo);
            manifest.files.push(
                grapharch_core::icon::write_licenses(&stage.path).await?,
            );
            manifest.diagnostics = diagnostics;
            manifest.policy = self.policy;
            let metadata = grapharch_yaml::to_string(&manifest)?;
            ensure!(
                metadata.len() as u64 <= files::METADATA_LIMIT,
                "publication manifest exceeds byte budget"
            );
            async_fs_io::write_bytes(
                stage.path.join("manifest.yaml"),
                (metadata).as_ref(),
            )
            .await?;
            if !files::promote(
                &stage,
                destination.clone(),
                ticket,
                self.coordination.clone(),
                plan.targets.nested().to_vec(),
            )
            .await?
            {
                return Ok(PublishOutcome::Superseded);
            }
            Ok(PublishOutcome::Published(Box::new(Publication {
                source: destination.clone(),
                directory: destination,
                manifest,
                later_links,
            })))
        }
        .await;
        stage.finish(result).await
    }
}
