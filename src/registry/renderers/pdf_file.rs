//! A PDF-only target owns exactly one file, its named PDF edition, inside a
//! destination directory that several PDF targets may share. Its manifest,
//! Typst source and notices live in the output root's coordination area, so
//! the shared directory holds only published PDFs.
use {
    super::{
        Publication,
        PublishOutcome,
        Publisher,
        pdf_limit::PdfLimit,
        suite::RendererSuite,
    },
    anyhow::{Context, Result, ensure},
    grapharch_preview::{DeferredPdf, Pdfs},
    grapharch_render_engine::{
        compile_engine as engine,
        model::Plan,
        owned_file::{COORDINATION, OwnedFile},
    },
    std::path::{Path, PathBuf},
    uuid::Uuid,
};

impl Publisher {
    pub async fn publish_pdf_file(
        &self,
        plan: &Plan,
        root: &Path,
        destination: PathBuf,
        job: &str,
    ) -> Result<PublishOutcome> {
        let name = plan
            .pdf_file
            .clone()
            .ok_or_else(|| anyhow::anyhow!("PDF target has no file name"))?;
        ensure!(
            !async_fs_io::try_exists(destination.join("manifest.yaml")).await?,
            "PDF target {} cannot publish {name} into {}: that directory is \
             owned by a directory publication",
            plan.target,
            destination.display()
        );
        let coordination =
            async_fs_io::canonicalize(root).await?.join(COORDINATION);
        async_fs_io::ensure_dir(&coordination).await?;
        let stage = coordination.join(format!("stage-{}", Uuid::new_v4()));
        async_fs_io::create_dir(&stage).await?;
        let result = async {
            let mut files = plan.images.write(plan, &stage).await?;
            let theme = grapharch_renderers_pdf::theme(plan).await?;
            files.extend(
                grapharch_renderers_pdf::write_logo(plan, &theme, &stage)
                    .await?,
            );
            let (diagnostics, document_files) =
                RendererSuite::write_document(plan, &stage).await?;
            files.extend(document_files);
            let pdf = self.compile(&stage).await.map_err(|error| {
                match PdfLimit::caused(error) {
                    Ok(limit) => limit.failure(plan.target.as_str(), &name),
                    Err(error) => error,
                }
            })?;
            async_fs_io::write_bytes(stage.join(&name), (pdf).as_ref()).await?;
            files.push(grapharch_core::icon::write_licenses(&stage).await?);
            files.push("main.typ".into());
            let mut manifest = plan.manifest(job);
            manifest.files = vec![name.clone()];
            manifest.pdf = Some(name.clone());
            manifest.diagnostics = diagnostics;
            manifest.policy = self.policy;
            async_fs_io::write_bytes(
                stage.join("manifest.yaml"),
                (grapharch_yaml::to_string(&manifest)?).as_ref(),
            )
            .await?;
            let (from, to) = (stage.clone(), destination.clone());
            let (project, target) =
                (manifest.project.clone(), manifest.target.clone());
            let (coordination, root) = (coordination.clone(), root.to_owned());
            let replaces_editions = self.replaces_editions;
            let source = async_fs_io::with_blocking_fs(
                move |filesystem| -> Result<PathBuf> {
                    let record = OwnedFile::new(
                        filesystem,
                        &coordination,
                        &to,
                        &name,
                        &root,
                    )?;
                    let lease = record.lease(filesystem)?;
                    record.check_owner(
                        filesystem, &lease, &to, &project, &target,
                    )?;
                    record.replace(
                        filesystem,
                        &lease,
                        &from.join(&name),
                        &from,
                        &to,
                        &files,
                    )?;
                    lease.release(filesystem)?;
                    if replaces_editions {
                        for other in record.others(
                            filesystem,
                            &coordination,
                            &to,
                            &root,
                            &project,
                            &target,
                        )? {
                            let lease = other.lease(filesystem)?;
                            other.check_owner(
                                filesystem, &lease, &to, &project, &target,
                            )?;
                            other.withdraw(filesystem, &lease, &to)?;
                            lease.release(filesystem)?;
                        }
                    }
                    Ok(record.directory)
                },
            )
            .await?;
            Ok(PublishOutcome::Published(Box::new(Publication {
                later_links: None,
                source,
                directory: destination.clone(),
                manifest,
            })))
        }
        .await;
        match async_fs_io::remove_dir_all(&stage).await {
            Err(error)
                if error.kind() != Some(std::io::ErrorKind::NotFound) =>
            {
                return Err(error.into());
            },
            _ => {},
        }
        result
    }

    pub async fn compile_website_pdf(
        &self,
        plan: &Plan,
        catalog: &grapharch_renderers_website::Catalog,
        site_stage: &Path,
    ) -> Result<Vec<u8>> {
        if self.pdfs == Pdfs::Deferred {
            return Ok(DeferredPdf::BYTES.to_vec());
        }
        let stage =
            grapharch_render_engine::staging::Staging::new(site_stage).await?;
        let result = async {
            plan.images.write(plan, &stage.path).await?;
            let theme = grapharch_renderers_pdf::theme(plan).await?;
            grapharch_renderers_pdf::write_logo(plan, &theme, &stage.path)
                .await?;
            grapharch_renderers_pdf::write(
                plan,
                &stage.path,
                &plan.quality,
                Some(catalog),
            )
            .await?;
            self.compile(&stage.path).await
        }
        .await;
        stage.finish(result).await
    }

    /// The PDF of the Typst document in `stage`, or its stand-in when a
    /// preview defers it.
    pub async fn compile(&self, stage: &Path) -> Result<Vec<u8>> {
        if self.pdfs == Pdfs::Deferred {
            return Ok(DeferredPdf::BYTES.to_vec());
        }
        let source = async_fs_io::metadata(stage.join("main.typ")).await?.len();
        ensure!(
            source <= self.capacity.typst_bytes,
            PdfLimit::Source(self.capacity.typst_bytes)
        );
        tracing::info!(bytes = source, "Typst source written");
        let assets = self
            .assets
            .get_or_try_init(engine::Assets::load)
            .await?
            .clone();
        let pdf = engine::compile(
            stage.to_owned(),
            assets,
            self.compile_slots.clone(),
        )
        .await?;
        ensure!(
            pdf.len() as u64 <= self.capacity.pdf_bytes,
            PdfLimit::Artifact(self.capacity.pdf_bytes)
        );
        Ok(pdf)
    }
}

/// The retained Typst source of a PDF edition published by a PDF-only target,
/// given the output root and the PDF's path inside it.
pub async fn typst_source(root: &Path, pdf: &Path) -> Result<PathBuf> {
    let root = async_fs_io::canonicalize(root).await?;
    let pdf = async_fs_io::canonicalize(pdf).await?;
    let relative = pdf
        .strip_prefix(&root)
        .context("PDF lies outside the output root")?;
    let key = OwnedFile::key(relative);
    Ok(root
        .join(COORDINATION)
        .join("files")
        .join(key)
        .join("main.typ"))
}
