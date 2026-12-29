//! The search index of a website, in the form that its size asks for.
use {
    super::words::Words,
    anyhow::Result,
    grapharch_core::{
        diagnostics::Diagnostic,
        publication_capacity::PublicationCapacity,
    },
    serde::Serialize,
    std::path::{Path, PathBuf},
};

/// The file that the search dialog loads.
pub(super) const FILE: &str = "search-index.json";

/// Most pages of an index that has the text of its pages.
const MAX_RECORDS: usize = 10_000;

/// A page that search finds.
#[derive(Serialize)]
pub(super) struct Record {
    pub(super) title: String,
    pub(super) route: String,
    pub(super) text:  String,
    /// Of the page of a thing, what search finds it by when its text has no
    /// room: its class and its identifiers.
    #[serde(skip)]
    pub(super) names: Option<String>,
}

impl Record {
    fn bytes(&self) -> usize {
        self.title.len() +
            self.route.len() +
            self.text.len() +
            self.names.as_ref().map_or(0, String::len)
    }
}

/// The index being written, one page at a time. Of a small website it is the
/// text of the pages. A browser would need much memory for the text of a
/// large one, so that index has its words instead; both find the same pages.
pub(super) struct Index {
    stage:    PathBuf,
    /// The most bytes of the file.
    capacity: usize,
    /// The most text of an index without words.
    whole:    usize,
    // bounded: `whole`, one page more and MAX_RECORDS.
    records:  Vec<Record>,
    bytes:    usize,
    words:    Option<Words>,
}

impl Index {
    pub(super) fn new(stage: &Path, capacity: &PublicationCapacity) -> Self {
        Self {
            stage:    stage.to_owned(),
            capacity: capacity.search_bytes,
            whole:    capacity.search_text_bytes.min(capacity.search_bytes),
            records:  Vec::new(),
            bytes:    0,
            words:    None,
        }
    }

    pub(super) async fn record(&mut self, record: Record) -> Result<()> {
        if let Some(words) = &mut self.words {
            return words.record(record).await;
        }
        self.bytes += record.bytes();
        self.records.push(record);
        if self.bytes > self.whole || self.records.len() > MAX_RECORDS {
            let mut words = Words::new(&self.stage, self.capacity);
            for record in std::mem::take(&mut self.records) {
                words.record(record).await?;
            }
            self.words = Some(words);
        }
        Ok(())
    }

    /// Write the index; the issues say which part of the website it leaves
    /// out.
    pub(super) async fn finish(
        self,
        files: &mut Vec<String>,
    ) -> Result<Vec<Diagnostic>> {
        files.push(FILE.into());
        if let Some(words) = self.words {
            return words.finish(files).await;
        }
        async_fs_io::write_bytes(
            self.stage.join(FILE),
            serde_json::to_vec(&self.records)?.as_ref(),
        )
        .await?;
        Ok(Vec::new())
    }
}
