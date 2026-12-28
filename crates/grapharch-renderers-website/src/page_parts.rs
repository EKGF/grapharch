//! Parts that pages have in common, each in one file that they load.
//!
//! A website with thousands of pages repeats its menu on each of them. A
//! large part is written once instead, as a script that hands its HTML over.
//! The page has a short form of the part, which `grapharch.js` replaces while
//! the page loads, before the reader sees it. Without JavaScript, or without
//! the file, the short form stays.
mod shared_html;
mod short_menu;

pub(super) use short_menu::ShortMenu;
use {
    anyhow::Result,
    grapharch_render_engine::artifact_budget::PAGE_PARTS,
    sha2::{Digest, Sha256},
    shared_html::{SharedHtml, State},
    std::{
        collections::BTreeSet,
        fmt,
        path::Path,
        sync::{Mutex, MutexGuard, PoisonError},
    },
};

/// The directory of the parts and of the texts that search shows.
pub(super) const DIRECTORY: &str = "grapharch-parts";

/// Largest part, in bytes, that every page has itself. The pages of a small
/// website are then complete without JavaScript.
const MAX_WHOLE: usize = 8 * 1024;

/// Whether `path` is in the directory of the parts.
pub(super) fn owns(path: &str) -> bool {
    path.split('/')
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case(DIRECTORY))
}

/// The name of a part, which its content gives: a changed part has another
/// address, so that no browser keeps the previous one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PartName(String);

impl PartName {
    const BYTES: usize = 10;

    fn of(html: &str) -> Self {
        Self(hex::encode(&Sha256::digest(html)[..Self::BYTES]))
    }

    fn file(&self) -> String { format!("{DIRECTORY}/{self}.js") }
}

impl fmt::Display for PartName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The parts of a website.
#[derive(Default)]
pub(super) struct PageParts(Mutex<Shelf>);

#[derive(Default)]
struct Shelf {
    // bounded: PAGE_PARTS.
    names:   BTreeSet<PartName>,
    /// Parts that have no file yet.
    // bounded: those of one page, as each page is followed by `write`.
    waiting: Vec<(PartName, String)>,
}

impl PageParts {
    fn shelf(&self) -> MutexGuard<'_, Shelf> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The name of the part `html`, unless the website has too many.
    fn name(&self, html: String) -> Option<PartName> {
        let name = PartName::of(&html);
        let mut shelf = self.shelf();
        if !shelf.names.contains(&name) {
            if shelf.names.len() == PAGE_PARTS {
                return None;
            }
            shelf.names.insert(name.clone());
            shelf.waiting.push((name.clone(), html));
        }
        Some(name)
    }

    /// Write the files of the parts that have none yet.
    pub(super) async fn write(
        &self,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        let waiting = std::mem::take(&mut self.shelf().waiting);
        if waiting.is_empty() {
            return Ok(());
        }
        async_fs_io::ensure_dir(stage.join(DIRECTORY)).await?;
        for (name, html) in waiting {
            let file = name.file();
            let html = serde_json::to_string(&html)?;
            async_fs_io::write_bytes(
                stage.join(&file),
                format!("graphArch.part(\"{name}\",{html});\n").as_ref(),
            )
            .await?;
            files.push(file);
        }
        Ok(())
    }

    /// The parts that one page uses, whose path to the website root is
    /// `prefix`.
    pub(super) fn of_page<'a>(&'a self, prefix: &'a str) -> PartsOfPage<'a> {
        PartsOfPage { parts: self, prefix, used: BTreeSet::new() }
    }
}

/// The parts that one page uses. Any large part of a page that others repeat
/// can be placed: it then costs the page its short form only.
pub(super) struct PartsOfPage<'a> {
    parts:  &'a PageParts,
    prefix: &'a str,
    // bounded: the calls of `place` for one page.
    used:   BTreeSet<PartName>,
}

impl PartsOfPage<'_> {
    /// `html` where the page shows it: the HTML itself when it is small,
    /// else its `short` form, which the page replaces with the shared part.
    /// `short` gets the page's path to the website root.
    pub(super) fn place(
        &mut self,
        html: &str,
        short: impl FnOnce(&str) -> String,
    ) -> Placed {
        if html.len() <= MAX_WHOLE {
            return Placed { html: html.to_owned(), fill: String::new() };
        }
        let shared = SharedHtml::of(html, self.prefix).and_then(
            |SharedHtml { html, state }| Some((self.parts.name(html)?, state)),
        );
        let Some((name, state)) = shared else {
            return Placed { html: html.to_owned(), fill: String::new() };
        };
        let placed = Placed {
            html: short(self.prefix),
            fill: self.fill(&name, &state),
        };
        self.used.insert(name);
        placed
    }

    fn fill(&self, name: &PartName, state: &State) -> String {
        format!(
            "<script>graphArch.fill(\"{name}\",\"{}\",{state})</script>",
            self.prefix
        )
    }

    /// The elements of the page's head that load the parts.
    pub(super) fn head(&self) -> String {
        self.used
            .iter()
            .map(|name| {
                format!(
                    "<script src=\"{}{}\"></script>",
                    self.prefix,
                    name.file()
                )
            })
            .collect()
    }
}

/// A part in its place on a page.
pub(super) struct Placed {
    /// The part itself, or its short form.
    html: String,
    /// The script that replaces the short form; empty for the part itself.
    fill: String,
}

impl Placed {
    /// The part, after `change` has added what only this page has. In the
    /// browser an outline that it adds moves into the shared part.
    pub(super) fn with(self, change: impl FnOnce(String) -> String) -> Self {
        Self { html: change(self.html), fill: self.fill }
    }

    pub(super) fn html(self) -> String {
        if self.fill.is_empty() {
            return self.html;
        }
        format!(
            "<div class=\"page-part\">{}</div>{}",
            self.html, self.fill
        )
    }
}

#[cfg(test)]
mod tests;
