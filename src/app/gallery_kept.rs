//! The showcases that a preview keeps from one build for the next.
//!
//! A showcase is a complete build of its own, and most edits of the site
//! around the gallery leave all of them as they are.
use {
    super::{Case, Showcases},
    anyhow::{Result, bail},
    grapharch_collectors_repository::RepositoryState,
    grapharch_core::source_walk::SourceFingerprint,
    std::{
        fmt,
        path::{Path, PathBuf},
        sync::Arc,
    },
    tokio::sync::{Mutex, OwnedMutexGuard},
};

/// What a build does with the showcases of its site.
#[derive(Clone, Default)]
pub(crate) enum GalleryMemory {
    /// Build them, and keep none.
    #[default]
    None,
    /// Keep those of the newest build of a preview.
    Preview(Arc<Mutex<Option<Kept>>>),
    /// The build is itself a showcase. A repository that shows itself would
    /// never be ready.
    Refused,
}

impl GalleryMemory {
    /// Keep the showcases until one of their sources changes.
    pub(crate) fn preview() -> Self { Self::Preview(Arc::default()) }

    /// Build no showcases within a showcase.
    pub(crate) fn refused() -> Self { Self::Refused }

    /// Begin a build of the gallery at `root`. Its state is read before any
    /// of its files, so an edit during the build is seen by the next one.
    pub(super) async fn begin<'a>(
        &self,
        root: &'a Path,
        project: &'a str,
    ) -> Result<GalleryBuild<'a>> {
        let memory = match self {
            Self::Refused => {
                bail!("a showcase cannot show showcases of its own")
            },
            Self::None => None,
            Self::Preview(slot) => {
                Some((
                    slot.clone().lock_owned().await,
                    GalleryState::read(root, project).await?,
                ))
            },
        };
        Ok(GalleryBuild { root, project, memory })
    }
}

impl fmt::Debug for GalleryMemory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "GalleryMemory(none)",
            Self::Preview(_) => "GalleryMemory(preview)",
            Self::Refused => "GalleryMemory(refused)",
        })
    }
}

/// The showcases of one build, and what they were built from.
// bounded: one gallery, within its artifact budget, most of it on disk.
pub(crate) struct Kept {
    state:     GalleryState,
    showcases: Arc<Showcases>,
}

/// Everything local that decides what the showcases contain. A file may be
/// used by several showcases, so a change of any file builds all of them
/// again.
#[derive(Clone, Debug, PartialEq, Eq)]
struct GalleryState {
    root:       PathBuf,
    project:    String,
    files:      SourceFingerprint,
    repository: Option<RepositoryState>,
}

impl GalleryState {
    async fn read(root: &Path, project: &str) -> Result<Self> {
        Ok(Self {
            root:       root.to_owned(),
            project:    project.to_owned(),
            files:      SourceFingerprint::read(root).await?,
            repository: RepositoryState::read(root).await?,
        })
    }
}

/// One build of a gallery, which may take over the showcases of the build
/// before it.
pub(super) struct GalleryBuild<'a> {
    root:    &'a Path,
    project: &'a str,
    memory:  Option<(OwnedMutexGuard<Option<Kept>>, GalleryState)>,
}

impl GalleryBuild<'_> {
    pub(super) async fn showcases(
        self,
        cases: Vec<Case>,
        network: &grapharch_core::network::Network,
    ) -> Result<Arc<Showcases>> {
        let Self { root, project, memory } = self;
        let Some((mut kept, state)) = memory else {
            return Ok(Arc::new(
                Showcases::staged(cases, root, project, network).await?,
            ));
        };
        if let Some(kept) = kept.as_ref().filter(|kept| kept.state == state) {
            tracing::debug!("the showcases have not changed");
            return Ok(kept.showcases.clone());
        }
        // Two galleries are never held at once.
        *kept = None;
        let showcases =
            Arc::new(Showcases::staged(cases, root, project, network).await?);
        if showcases.succeeded() {
            *kept = Some(Kept { state, showcases: showcases.clone() });
        }
        Ok(showcases)
    }
}

#[cfg(test)]
#[path = "gallery_kept_tests.rs"]
mod tests;
