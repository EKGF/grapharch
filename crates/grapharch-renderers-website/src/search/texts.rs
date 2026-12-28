//! The texts of the pages of a large website, in files of which the browser
//! loads those with the excerpts that it shows.
use {
    crate::page_parts,
    anyhow::Result,
    std::path::{Path, PathBuf},
};

/// The size at which a file is complete.
const MAX_FILE: usize = 256 * 1024;

pub(super) struct Texts {
    stage: PathBuf,
    /// The number of the first page of each file.
    // bounded: the text of a website, in files of MAX_FILE.
    first: Vec<usize>,
    /// The texts of the last file, which is not written yet.
    // bounded: MAX_FILE and one page.
    open: Vec<String>,
    bytes: usize,
}

impl Texts {
    pub(super) fn new(stage: &Path) -> Self {
        Self {
            stage: stage.to_owned(),
            first: Vec::new(),
            open:  Vec::new(),
            bytes: 0,
        }
    }

    fn file(number: usize) -> String {
        format!("{}/search-{number}.json", page_parts::DIRECTORY)
    }

    pub(super) async fn add(
        &mut self,
        page: usize,
        text: String,
    ) -> Result<()> {
        if self.open.is_empty() {
            self.first.push(page);
        }
        self.bytes += text.len();
        self.open.push(text);
        if self.bytes >= MAX_FILE {
            self.write().await?;
        }
        Ok(())
    }

    async fn write(&mut self) -> Result<()> {
        if self.open.is_empty() {
            return Ok(());
        }
        async_fs_io::ensure_dir(self.stage.join(page_parts::DIRECTORY)).await?;
        async_fs_io::write_bytes(
            self.stage.join(Self::file(self.first.len() - 1)),
            serde_json::to_vec(&self.open)?.as_ref(),
        )
        .await?;
        self.open.clear();
        self.bytes = 0;
        Ok(())
    }

    /// Write the last file, and give the number of the first page of each.
    pub(super) async fn finish(
        &mut self,
        files: &mut Vec<String>,
    ) -> Result<Vec<usize>> {
        self.write().await?;
        files.extend((0..self.first.len()).map(Self::file));
        Ok(std::mem::take(&mut self.first))
    }
}
