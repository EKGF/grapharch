//! A PDF-only target owns exactly one file, its named PDF edition, inside a
//! destination directory that several PDF targets may share. Its manifest,
//! Typst source and notices live in the output root's coordination area, so
//! the shared directory holds only published PDFs.
use {
    super::{Publication, PublishOutcome, Publisher},
    crate::publication::renderers::engine::{
        compile_engine as engine,
        model::Plan,
        owned_file::{COORDINATION, OwnedFile},
    },
    anyhow::{Context, Result, ensure},
    std::path::{Path, PathBuf},
    uuid::Uuid,
};

impl Publisher {
    pub(in crate::publication::renderers) async fn publish_pdf_file(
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
            let theme =
                crate::publication::renderers::engine::typst::theme(plan)
                    .await?;
            files.extend(
                crate::publication::renderers::engine::cover::write_logo(
                    plan, &theme, &stage,
                )
                .await?,
            );
            let diagnostics =
                crate::publication::renderers::engine::content::write(
                    plan, &stage,
                )
                .await?;
            let pdf = self.compile(&stage).await?;
            async_fs_io::write_bytes(stage.join(&name), (pdf).as_ref()).await?;
            files.push(
                crate::publication::core::icon::write_licenses(&stage).await?,
            );
            files.push("main.typ".into());
            let mut manifest = plan.manifest(job);
            manifest.files = vec![name.clone()];
            manifest.pdf = Some(name.clone());
            manifest.diagnostics = diagnostics;
            manifest.policy = self.policy;
            async_fs_io::write_bytes(
                stage.join("manifest.yaml"),
                (serde_yaml::to_string(&manifest)?).as_ref(),
            )
            .await?;
            let (from, to) = (stage.clone(), destination.clone());
            let (project, target) =
                (manifest.project.clone(), manifest.target.clone());
            let (coordination, root) = (coordination.clone(), root.to_owned());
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
                    Ok(record.directory)
                },
            )
            .await?;
            Ok(PublishOutcome::Published(Box::new(Publication {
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

    pub(in crate::publication::renderers) async fn compile_website_pdf(
        &self,
        plan: &Plan,
        catalog: &crate::publication::renderers::engine::website::Catalog,
        site_stage: &Path,
    ) -> Result<Vec<u8>> {
        let stage =
            crate::publication::renderers::engine::staging::Staging::new(
                site_stage,
            )
            .await?;
        let result = async {
            plan.images.write(plan, &stage.path).await?;
            let theme =
                crate::publication::renderers::engine::typst::theme(plan)
                    .await?;
            crate::publication::renderers::engine::cover::write_logo(
                plan,
                &theme,
                &stage.path,
            )
            .await?;
            crate::publication::renderers::engine::content::write_typst(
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

    pub(in crate::publication::renderers) async fn compile(
        &self,
        stage: &Path,
    ) -> Result<Vec<u8>> {
        ensure!(
            async_fs_io::metadata(stage.join("main.typ")).await?.len() <=
                crate::publication::core::family_limits::TYPST_SOURCE_BYTES,
            "Typst source exceeds compilation budget"
        );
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
            pdf.len() as u64 <=
                crate::publication::core::family_limits::ARTIFACT_BYTES,
            "PDF exceeds artifact byte budget"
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
