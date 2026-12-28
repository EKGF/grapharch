//! Whether anything a build may read has changed.
use {
    super::walker::GRAPHARCH_IGNORE,
    crate::environment_file::EnvironmentFile,
    anyhow::{Context, Result},
    sha2::{Digest, Sha256},
    std::{
        fs::Metadata,
        path::{Path, PathBuf},
        time::UNIX_EPOCH,
    },
};

/// The names, sizes and modification times of the files beneath a source,
/// as one digest. It covers every file the repository's ignore files keep,
/// hidden ones included, because configuration and images count as much as
/// pages. A `.env` file beside the source counts even when it is ignored, as
/// it usually is, because it can hold the login of an endpoint. Two equal
/// fingerprints need no new build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceFingerprint([u8; 32]);

impl SourceFingerprint {
    /// Fingerprint a source file, or every file beneath a directory.
    pub async fn read(source: &Path) -> Result<Self> {
        let source = source.to_owned();
        tokio::task::spawn_blocking(move || Self::walk(&source)).await?
    }

    fn walk(source: &Path) -> Result<Self> {
        let mut digest = Sha256::new();
        let walk = ignore::WalkBuilder::new(source)
            .hidden(false)
            .parents(false)
            .require_git(false)
            .follow_links(false)
            .add_custom_ignore_filename(GRAPHARCH_IGNORE)
            .filter_entry(|entry| entry.file_name() != ".git")
            .sort_by_file_path(Ord::cmp)
            .build();
        for entry in walk {
            // A file may vanish during the walk; its removal is a change of
            // its own, which the next walk sees.
            let Ok(entry) = entry else { continue };
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            Self::add(&mut digest, entry.path(), &metadata)?;
        }
        for (path, metadata) in Self::environment_files(source) {
            Self::add(&mut digest, &path, &metadata)?;
        }
        Ok(Self(digest.finalize().into()))
    }

    fn add(
        digest: &mut Sha256,
        path: &Path,
        metadata: &Metadata,
    ) -> Result<()> {
        if metadata.is_dir() {
            return Ok(());
        }
        let modified = metadata
            .modified()
            .context("read a modification time")?
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        let path = path.as_os_str().as_encoded_bytes();
        digest.update((path.len() as u64).to_le_bytes());
        digest.update(path);
        digest.update(metadata.len().to_le_bytes());
        digest.update(modified.to_le_bytes());
        Ok(())
    }

    /// The environment files directly in `source`, ignored ones included.
    fn environment_files(source: &Path) -> Vec<(PathBuf, Metadata)> {
        let Ok(entries) = std::fs::read_dir(source) else {
            // A single source file has no folder of its own.
            return Vec::new();
        };
        // bounded: the environment files of one folder.
        let mut files: Vec<_> = entries
            .flatten()
            .filter(|entry| EnvironmentFile::is(&entry.path()))
            .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?)))
            .collect();
        files.sort_by(|(a, _), (b, _)| a.cmp(b));
        files
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_files_a_build_may_read_change_the_fingerprint() -> Result<()>
    {
        let root = tempfile::tempdir()?;
        let write = |path: &str, body: &str| {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };
        write(".gitignore", "target/\n.env.local\n");
        write("guide.md", "# Guide");
        let read = || SourceFingerprint::read(root.path());
        let first = read().await?;
        assert_eq!(first, read().await?);
        write("target/debug/log.txt", "built");
        write(".git/index", "staged");
        assert_eq!(first, read().await?, "ignored files do not count");
        write(".grapharch/project.ttl", "# overlay");
        let configured = read().await?;
        assert_ne!(first, configured, "hidden configuration counts");
        write(".env.local", "A=1");
        let signed_in = read().await?;
        assert_ne!(configured, signed_in, "an ignored login counts");
        write(".env.local", "A=12");
        assert_ne!(signed_in, read().await?);
        write("guide.md", "# Longer guide");
        assert_ne!(configured, read().await?);
        Ok(())
    }
}
