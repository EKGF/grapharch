//! Where a target's definitions retain the documentation graph inside its
//! publication, so pages can link to it with a portable relative reference.
use {
    crate::{app::quick_build::references, registry::renderers::Publication},
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::{dataset::Dataset, view::RevisionView},
    oxrdf::{NamedNode, Term},
    std::path::{Component, Path, PathBuf},
};

/// A validated `ga:documentationGraphPath`: a relative N-Quads file path
/// beneath the target's destination.
pub(crate) struct GraphPlacement {
    relative: String,
}

impl GraphPlacement {
    /// Read the target's declared placement, if any.
    pub(crate) async fn of(
        view: &RevisionView,
        target: &NamedNode,
    ) -> Result<Option<Self>> {
        match view.optional(target, "documentationGraphPath").await? {
            None => Ok(None),
            Some(Term::Literal(path)) => {
                Self::try_new(path.value())
                    .with_context(|| {
                        format!("{target} ga:documentationGraphPath")
                    })
                    .map(Some)
            },
            Some(_) => {
                bail!("{target} ga:documentationGraphPath must be a literal")
            },
        }
    }

    /// Retain the exported graph where the publication's target places it, as
    /// one of the files of the publication.
    pub(crate) async fn retain_declared(
        dataset: &Dataset,
        publication: &mut Publication,
        archive: &Path,
    ) -> Result<()> {
        if let Some(placement) =
            Self::of_publication(dataset, publication).await?
        {
            placement.adopt(publication, archive).await?;
        }
        Ok(())
    }

    async fn of_publication(
        dataset: &Dataset,
        publication: &Publication,
    ) -> Result<Option<Self>> {
        let view = RevisionView::new(
            dataset.clone(),
            NamedNode::new(&publication.manifest.input_revision)?,
        );
        let target = NamedNode::new(&publication.manifest.target)?;
        Self::of(&view, &target).await
    }

    /// Publish the graph in `dataset` where the publication's target places
    /// it, as one of the files of the publication.
    pub(crate) async fn publish_declared(
        dataset: &Dataset,
        publication: &mut Publication,
    ) -> Result<()> {
        let Some(placement) =
            Self::of_publication(dataset, publication).await?
        else {
            return Ok(());
        };
        let archive = tempfile::Builder::new()
            .prefix("grapharch-graph-")
            .suffix(".nq")
            .tempfile()?
            .into_temp_path();
        dataset.export(archive.to_path_buf()).await?;
        references::append(
            &archive,
            &publication
                .directory
                .join(grapharch_core::reference::RECORD_FILE),
        )
        .await?;
        placement.adopt(publication, &archive).await?;
        Ok(())
    }

    fn try_new(value: &str) -> Result<Self> {
        let path = Path::new(value);
        ensure!(
            !value.is_empty() &&
                value.len() <= 1024 &&
                !value.contains('\\') &&
                path.components()
                    .all(|part| matches!(part, Component::Normal(_))),
            "documentation graph path {value:?} must be relative, separated \
             by / and free of traversal"
        );
        ensure!(
            path.extension().is_some_and(|extension| extension == "nq"),
            "documentation graph path {value:?} must name an N-Quads (.nq) \
             file"
        );
        Ok(Self { relative: value.to_owned() })
    }

    /// Copy the exported documentation graph into the publication, which then
    /// owns the file, and return its path in the publication. A publication
    /// file of the same name is a conflict, not something to overwrite.
    pub(crate) async fn adopt(
        &self,
        publication: &mut Publication,
        archive: &Path,
    ) -> Result<String> {
        ensure!(
            !publication.manifest.files.contains(&self.relative),
            "documentation graph path {} conflicts with a published file",
            self.relative
        );
        let destination: PathBuf = publication.directory.join(&self.relative);
        // A publication in the output root has the exported graph itself.
        if destination == archive {
            return Ok(self.relative.clone());
        }
        ensure!(
            async_fs_io::symlink_metadata(&destination).await.is_err(),
            "documentation graph path {} already exists",
            self.relative
        );
        if let Some(parent) = destination.parent() {
            async_fs_io::ensure_dir(parent).await?;
        }
        async_fs_io::copy(archive, &destination)
            .await
            .with_context(|| {
                format!(
                    "retain documentation graph at {}",
                    destination.display()
                )
            })?;
        publication.adopt([self.relative.clone()]).await?;
        Ok(self.relative.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::GraphPlacement;

    #[test]
    fn placements_are_portable_relative_n_quads_paths() {
        for value in ["documentation.nq", "graph/documentation.nq"] {
            assert!(GraphPlacement::try_new(value).is_ok(), "{value}");
        }
        for value in [
            "",
            "/documentation.nq",
            "../documentation.nq",
            "./documentation.nq",
            "graph\\documentation.nq",
            "documentation.ttl",
        ] {
            assert!(GraphPlacement::try_new(value).is_err(), "{value}");
        }
    }
}
