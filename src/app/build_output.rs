//! Where a command writes, and what it says about that.
use {
    super::{project_directory::ProjectDirectory, quick_build},
    anyhow::{Context, Result},
    grapharch_preview::{Chosen, OutputDirectory, ShownPath},
    grapharch_render_engine::output_claim::OutputClaim,
    std::path::{Path, PathBuf},
};

/// The output directory of one build.
pub(crate) struct BuildOutput {
    path:    PathBuf,
    /// `None` for a directory that the user chose for builds: it is written
    /// as it is, without files of GraphArch's own.
    managed: Option<OutputDirectory>,
}

impl BuildOutput {
    /// The directory for a build of `source`, a canonical path: `chosen`, or
    /// the default one, which is created.
    pub(crate) async fn of(
        source: &Path,
        chosen: Option<&Path>,
    ) -> Result<Self> {
        let Some(path) = chosen else {
            let managed = Self::by_default(source).await?;
            return Ok(Self {
                path:    managed.path().to_owned(),
                managed: Some(managed),
            });
        };
        async_fs_io::ensure_dir(path)
            .await
            .with_context(|| OutputDirectory::unwritable(path))?;
        // A preview may be serving it.
        let managed = if OutputDirectory::exists(path).await? {
            Some(OutputDirectory::acquire(path, Chosen::Explicitly).await?)
        } else {
            None
        };
        Ok(Self { path: path.to_owned(), managed })
    }

    /// The directory for a preview of `source`, a canonical path.
    pub(crate) async fn of_preview(
        source: &Path,
        chosen: Option<&Path>,
    ) -> Result<OutputDirectory> {
        match chosen {
            Some(path) => {
                OutputDirectory::acquire(path, Chosen::Explicitly).await
            },
            None => Self::by_default(source).await,
        }
    }

    async fn by_default(source: &Path) -> Result<OutputDirectory> {
        let project = ProjectDirectory::of(source).await?;
        project.prepare().await?;
        OutputDirectory::acquire(&project.output(), Chosen::ByDefault).await
    }

    pub(crate) fn path(&self) -> &Path { &self.path }

    /// What a build of `source`, a canonical path, may replace here: the
    /// earlier output of the same sources, and in the default directory the
    /// output of any project.
    pub(crate) async fn claim(&self, source: &Path) -> Result<OutputClaim> {
        let claim = quick_build::output_claim(source).await?;
        let default = ProjectDirectory::of(source).await?.output();
        let default = async_fs_io::canonicalize(&default).await.ok();
        let path = async_fs_io::canonicalize(&self.path).await?;
        Ok(if default == Some(path) {
            claim.whole()
        } else {
            claim
        })
    }

    /// The files are about to change.
    pub(crate) async fn begin(&self) -> Result<()> {
        match &self.managed {
            Some(managed) => managed.begin().await,
            None => Ok(()),
        }
    }

    /// The build whose home directory is `home` is complete.
    pub(crate) async fn complete(&self, home: &Path) -> Result<()> {
        match &self.managed {
            Some(managed) => managed.complete(home).await,
            None => Ok(()),
        }
    }

    /// Say what is built, and where its files go.
    pub(crate) async fn announce(source: &Path, output: &Path) -> Result<()> {
        let output = async_fs_io::canonicalize(output).await?;
        println!("Building {}", ShownPath::of(source).await);
        println!("Output: {}", ShownPath::of(&output).await);
        Ok(())
    }
}
