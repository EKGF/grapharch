//! The search index of a large website: its words, each with its pages.
use {
    super::{
        index::{FILE, Record},
        texts::Texts,
    },
    anyhow::Result,
    grapharch_core::diagnostics::{Diagnostic, Severity},
    serde::Serialize,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
    },
};

/// The part of the index kept for the titles of pages whose words no longer
/// fit: one quarter.
const TITLES: usize = 4;
/// The part of the index that also the classes and identifiers of things
/// leave to titles: one eighth.
const THING_TITLES: usize = 8;
/// Stable diagnostic code of pages that search finds by title only.
const OVER_BUDGET: &str = "search-text-over-budget";
/// Stable diagnostic code of things that search finds by name, class and
/// identifiers only.
const THINGS: &str = "search-things-over-budget";
/// Stable diagnostic code of pages that search does not find.
const LEFT_OUT: &str = "search-pages-over-budget";

/// The pages that have a word.
#[derive(Default)]
struct Found {
    /// The number of the last of them.
    last: usize,
    /// How far each is from the one before it, in base 36.
    gaps: String,
}

impl Found {
    fn gap(&self, page: usize) -> String {
        let mut rest = page - self.last;
        let mut digits = Vec::new(); // bounded: the digits of one number.
        loop {
            let digit = char::from_digit((rest % 36) as u32, 36);
            digits.push(digit.expect("a digit of base 36"));
            rest /= 36;
            if rest == 0 {
                return digits.into_iter().rev().collect();
            }
        }
    }

    fn add(&mut self, page: usize) {
        if !self.gaps.is_empty() {
            self.gaps.push(' ');
        }
        let gap = self.gap(page);
        self.gaps.push_str(&gap);
        self.last = page;
    }
}

/// The file as `search_index.js` reads it.
#[derive(Serialize)]
struct Written<'a> {
    /// The title and the route of each page.
    pages: &'a [(String, String)],
    /// The first page of each file with texts.
    texts: &'a [usize],
    /// The words, one on each line, in lower case.
    words: String,
    /// For each line of `words`, the pages that have the word.
    found: String,
}

/// The index being written. A word is what is between spaces, so that every
/// part of the text that a reader can look for is within one word.
pub(super) struct Words {
    stage:      PathBuf,
    /// The most bytes of the file.
    capacity:   usize,
    /// The bytes that the file has so far.
    bytes:      usize,
    // bounded: `capacity`.
    pages:      Vec<(String, String)>,
    // bounded: `capacity`.
    words:      BTreeMap<String, Found>,
    texts:      Texts,
    /// Pages whose words no longer fit.
    title_only: usize,
    /// Things whose words no longer fit.
    things:     usize,
    /// Those of them whose class and identifiers do not fit either.
    named:      usize,
    /// Pages that are not in the index.
    left_out:   usize,
}

impl Words {
    /// The bytes of the file beside its pages, words and texts.
    const FRAME: usize = 64;
    /// The bytes of an escaped line end of `words` and one of `found`.
    const LINES: usize = 4;
    /// The bytes of the number of a page in the list of texts, at most.
    const NUMBER: usize = 8;

    pub(super) fn new(stage: &Path, capacity: usize) -> Self {
        Self {
            stage: stage.to_owned(),
            capacity,
            bytes: Self::FRAME,
            pages: Vec::new(),
            words: BTreeMap::new(),
            texts: Texts::new(stage),
            title_only: 0,
            things: 0,
            named: 0,
            left_out: 0,
        }
    }

    pub(super) async fn record(&mut self, record: Record) -> Result<()> {
        let page = (record.title, record.route);
        let bytes = serde_json::to_string(&page)?.len() + 1 + Self::NUMBER;
        if self.bytes + bytes > self.capacity {
            self.left_out += 1;
            return Ok(());
        }
        self.bytes += bytes;
        let number = self.pages.len();
        self.pages.push(page);
        let room = self.capacity - self.capacity / TITLES;
        let text = if self.add(number, &record.text, room)? {
            record.text
        } else if let Some(names) = record.names {
            let room = self.capacity - self.capacity / THING_TITLES;
            self.things += 1;
            self.named += usize::from(!self.add(number, &names, room)?);
            names
        } else {
            self.title_only += 1;
            String::new()
        };
        self.texts.add(number, text).await
    }

    /// Add the words of the page `number`, if the index then has at most
    /// `room` bytes.
    fn add(&mut self, number: usize, text: &str, room: usize) -> Result<bool> {
        let text = text.to_lowercase();
        let words: BTreeSet<&str> = text.split_whitespace().collect(); // bounded: one page.
        let mut bytes = 0;
        for word in &words {
            bytes += 1 + match self.words.get(*word) {
                Some(found) => found.gap(number).len(),
                None => {
                    serde_json::to_string(word)?.len() +
                        Self::LINES +
                        Found::default().gap(number).len()
                },
            };
        }
        if self.bytes + bytes > room {
            return Ok(false);
        }
        self.bytes += bytes;
        for word in words {
            match self.words.get_mut(word) {
                Some(found) => found.add(number),
                None => {
                    self.words.entry(word.to_owned()).or_default().add(number);
                },
            }
        }
        Ok(true)
    }

    pub(super) async fn finish(
        mut self,
        files: &mut Vec<String>,
    ) -> Result<Vec<Diagnostic>> {
        let first = self.texts.finish(files).await?;
        let mut words = String::new();
        let mut found = String::new();
        for (word, pages) in &self.words {
            if !words.is_empty() {
                words.push('\n');
                found.push('\n');
            }
            words.push_str(word);
            found.push_str(&pages.gaps);
        }
        let written =
            Written { pages: &self.pages, texts: &first, words, found };
        async_fs_io::write_bytes(
            self.stage.join(FILE),
            serde_json::to_vec(&written)?.as_ref(),
        )
        .await?;
        Ok(self.issues())
    }

    fn issues(&self) -> Vec<Diagnostic> {
        let mebibytes = self.capacity / (1024 * 1024);
        let left_out = (self.left_out > 0).then(|| {
            Diagnostic::new(
                Severity::Error,
                LEFT_OUT,
                format!(
                    "search does not find {} of {} pages, because the search \
                     index holds at most {mebibytes} MiB",
                    self.left_out,
                    self.left_out + self.pages.len(),
                ),
                "website",
            )
            .suggest("Publish the content in several websites")
        });
        let title_only = (self.title_only > 0).then(|| {
            Diagnostic::new(
                Severity::Error,
                OVER_BUDGET,
                format!(
                    "the text of {} of {} pages is not searchable, because \
                     the search index holds at most {mebibytes} MiB; search \
                     finds them by title",
                    self.title_only,
                    self.pages.len(),
                ),
                "website",
            )
            .suggest(
                "Leave large data files out with ga:excludeSourcePath or \
                 ga:excludeSourcePattern",
            )
        });
        left_out
            .into_iter()
            .chain(title_only)
            .chain(self.short_things())
            .collect()
    }

    /// The things of which the index has no text. Their pages are complete,
    /// and search finds them by what a reader most likely looks for.
    fn short_things(&self) -> Option<Diagnostic> {
        let named = match self.named {
            0 => String::new(),
            named => format!(", and {named} of them by name only"),
        };
        (self.things > 0).then(|| {
            Diagnostic::new(
                Severity::Info,
                THINGS,
                format!(
                    "search finds {} things by name, class and identifiers, \
                     not by the rest of their text{named}, because the search \
                     index holds at most {} MiB",
                    self.things,
                    self.capacity / (1024 * 1024),
                ),
                "website",
            )
        })
    }
}
