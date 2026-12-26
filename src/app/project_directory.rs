//! `.grapharch/` in the source directory: the configuration, which belongs in
//! version control, and the default output, which does not.
use {
    super::quick_build,
    anyhow::{Context, Result},
    grapharch_core::source_walk::GRAPHARCH_DIRECTORY,
    grapharch_preview::OutputDirectory,
    std::path::{Path, PathBuf},
};

/// The default output directory, in `.grapharch/`.
const OUTPUT: &str = "output";
/// The line of `.grapharch/.gitignore` for the default output.
const IGNORED: &str = "/output/";
/// The configuration file that GraphArch looks for first.
const CONFIGURATION: &str = "grapharch.ttl";
/// More than any ignore file.
const IGNORE_BYTES: usize = 1024 * 1024;
/// The first configuration: examples in comments, which change nothing.
const STARTER: &str = include_str!("project_directory/grapharch.ttl");

/// The `.grapharch/` directory of one source.
pub(crate) struct ProjectDirectory {
    /// The source directory, or the directory of a source file.
    source: PathBuf,
    path:   PathBuf,
    /// The source is one file, whose build reads no configuration.
    file:   bool,
}

impl ProjectDirectory {
    /// The directory of `source`, a canonical path. Nothing is created.
    pub(crate) async fn of(source: &Path) -> Result<Self> {
        let file = async_fs_io::metadata(source).await?.is_file();
        let source = if file {
            source.parent().context("a file is in a directory")?
        } else {
            source
        };
        Ok(Self {
            path: source.join(GRAPHARCH_DIRECTORY),
            source: source.to_owned(),
            file,
        })
    }

    /// Where a build writes unless `--output` says otherwise.
    pub(crate) fn output(&self) -> PathBuf { self.path.join(OUTPUT) }

    /// Create what is missing: the directory, the line that keeps the output
    /// out of version control and, together with the directory only, a
    /// configuration file to start from. A file that was deleted later does
    /// not come back.
    pub(crate) async fn prepare(&self) -> Result<()> {
        let start = !self.file &&
            !async_fs_io::try_exists(&self.path).await? &&
            !quick_build::is_configured(&self.source).await?;
        let written = async {
            async_fs_io::ensure_dir(&self.path).await?;
            self.ignore_output().await?;
            if start {
                let mut file = async_fs_io::AsyncFile::create_new(
                    self.path.join(CONFIGURATION),
                )
                .await?;
                file.write_all(STARTER.as_bytes()).await?;
                file.flush().await?;
            }
            anyhow::Ok(())
        };
        written
            .await
            .with_context(|| OutputDirectory::unwritable(&self.output()))
    }

    /// Add the line for the output to `.gitignore`, unless it has one.
    async fn ignore_output(&self) -> Result<()> {
        let path = self.path.join(".gitignore");
        let present = if async_fs_io::try_exists(&path).await? {
            async_fs_io::read_bounded(&path, IGNORE_BYTES).await?
        } else {
            Vec::new()
        };
        let ignored = present.split(|byte| *byte == b'\n').any(|line| {
            matches!(
                line.trim_ascii_end(),
                b"/output/" | b"/output" | b"output/" | b"output"
            )
        });
        if ignored {
            return Ok(());
        }
        let mut line = String::new();
        if present.last().is_some_and(|last| *last != b'\n') {
            line.push('\n');
        }
        line.push_str(IGNORED);
        line.push('\n');
        let mut file = async_fs_io::AsyncFile::open_append(&path).await?;
        file.write_all(line.as_bytes()).await?;
        Ok(file.flush().await?)
    }
}

#[cfg(test)]
mod tests;
