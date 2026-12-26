//! Selected binary assets and the retained publication inventory artifact.
use {
    super::{artifact, page::PageWriter},
    anyhow::{Result, ensure},
};

impl PageWriter<'_> {
    /// Copy every selected plan asset into the stage, within the retained
    /// asset and image budgets, then the publication inventory if configured.
    pub(super) async fn write_assets(
        self,
        files: &mut Vec<String>,
    ) -> Result<()> {
        let Self { plan, stage, catalog, .. } = self;
        let mut assets = plan.assets().await?;
        let mut asset_bytes = 0u64;
        let mut image_bytes = 0u64;
        // bounded: the website's assets.
        let mut written = std::collections::HashSet::new();
        while let Some(row) = assets.next().await? {
            let id = grapharch_render_engine::model::node(&row["asset"])?;
            let asset = catalog.page(id)?;
            // A linked remote image is served by its host, not copied.
            if catalog.remote_images.delivery() ==
                grapharch_core::remote_image::Delivery::Link &&
                catalog.remote_images.allows_text(&asset.source)
            {
                continue;
            }
            // Two names of one asset; see [`super::catalog::Catalog`].
            if !written.insert(&asset.route) {
                continue;
            }
            ensure!(
                asset.binary,
                "selected publication asset must be binary"
            );
            asset_bytes +=
                plan.source.text(id, "contentSize").await?.parse::<u64>()?;
            ensure!(
                asset_bytes <=
                    grapharch_core::family_limits::RETAINED_ASSET_BYTES,
                "website assets exceed 512 MiB budget"
            );
            let image = plan.source.optional(id, "format").await?;
            if let Some(oxrdf::Term::Literal(mime)) = &image &&
                mime.value().starts_with("image/")
            {
                let size: u64 =
                    plan.source.text(id, "contentSize").await?.parse()?;
                ensure!(
                    size <= grapharch_core::image_assets::MAX_IMAGE_BYTES
                        as u64,
                    "image exceeds byte budget"
                );
                image_bytes += size;
                ensure!(image_bytes <= grapharch_core::image_assets::MAX_PUBLICATION_IMAGE_BYTES as u64, "publication images exceed total byte budget");
            }
            let output = stage.join(&asset.route);
            async_fs_io::ensure_dir(
                output
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("artifact has no parent"))?,
            )
            .await?;
            artifact::write(plan, id, &output).await?;
            if let Some(oxrdf::Term::Literal(mime)) = image &&
                mime.value().starts_with("image/")
            {
                let size = async_fs_io::metadata(&output).await?.len();
                ensure!(
                    size <= grapharch_core::image_assets::MAX_IMAGE_BYTES
                        as u64,
                    "image exceeds byte budget"
                );
                // An SVG may reference only remote images the profile allows.
                grapharch_core::image_assets::validate_with(
                    &async_fs_io::read_bounded(
                        &output,
                        grapharch_core::image_assets::MAX_IMAGE_BYTES,
                    )
                    .await?,
                    mime.value(),
                    grapharch_core::image_assets::SvgRemoteImages::Allowed(
                        &catalog.remote_images,
                    ),
                )?;
            }
            files.push(asset.route.clone());
        }
        if let Some(job) =
            grapharch_core::publication_inventory::model::configured_job(
                &plan.dataset,
                &plan.source,
                &plan.project,
            )
            .await?
        {
            ensure!(
                !files.iter().any(|path| path == "publication-versions.json"),
                "publication inventory artifact collides with authored content"
            );
            let inventory =
                grapharch_core::publication_inventory::model::Inventory::read(
                    &plan.dataset,
                    &plan.source,
                    &job.subject,
                )
                .await?;
            async_fs_io::write_bytes(
                stage.join("publication-versions.json"),
                (serde_json::to_vec_pretty(&inventory)?).as_ref(),
            )
            .await?;
            files.push("publication-versions.json".into());
        }
        Ok(())
    }
}
