//! What the components of a site name with their `id`, so that a reference
//! within a sentence leads to the block that has the same one.
use {
    super::MdxPage,
    crate::{
        anchor,
        page::{PageFormat, source_path},
    },
    anyhow::Result,
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    },
};

/// Most bytes of one page, as a collector reads it.
const PAGE_BYTES: usize = 1024 * 1024;
/// Most names of a site that are told apart. A reference to another one is
/// plain text.
const NAMES: usize = 128 * 1024;

/// The names on one page, one for each use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageNames {
    /// Those of components with content of their own.
    pub blocks:     Vec<String>, // bounded: the page.
    /// Those that a component within a sentence shows.
    pub references: Vec<String>, // bounded: the page.
}

#[derive(Debug, Default)]
struct Name {
    /// The page with the first block of this name.
    page:       Option<String>,
    blocks:     usize,
    references: usize,
}

/// The names of all MDX pages of a site.
#[derive(Debug, Default)]
pub struct SiteNames(BTreeMap<String, Name>); // bounded: NAMES.

/// The names of a site as one of its pages sees them.
#[derive(Clone, Copy, Default)]
pub struct NamesOn<'a>(Option<(&'a SiteNames, &'a str)>);

impl SiteNames {
    /// Read the MDX pages among `files`, which are beneath `root`. A page
    /// that cannot be read has no names; its collector reports it.
    pub async fn read(root: &Path, files: &[PathBuf]) -> Result<Self> {
        let mut names = Self::default();
        for path in files {
            if PageFormat::of(path) != Some(PageFormat::Mdx) {
                continue;
            }
            let Ok(bytes) = async_fs_io::read_bounded(path, PAGE_BYTES).await
            else {
                continue;
            };
            let Ok(text) = String::from_utf8(bytes) else {
                continue
            };
            let text = text.replace("\r\n", "\n");
            let body = text
                .strip_prefix("---\n")
                .and_then(|rest| rest.split_once("\n---\n"))
                .map_or(text.as_str(), |(_, body)| body);
            let page = MdxPage::read(body, 0, NamesOn::default())?;
            names.add(&source_path(root, path)?, page.names);
        }
        Ok(names)
    }

    fn add(&mut self, source: &str, page: PageNames) {
        for id in page.blocks {
            if let Some(name) = self.name(id) {
                name.blocks += 1;
                name.page.get_or_insert_with(|| source.to_owned());
            }
        }
        for id in page.references {
            if let Some(name) = self.name(id) {
                name.references += 1;
            }
        }
    }

    fn name(&mut self, id: String) -> Option<&mut Name> {
        if self.0.len() >= NAMES && !self.0.contains_key(&id) {
            return None;
        }
        Some(self.0.entry(id).or_default())
    }

    /// The names as the page at `source` sees them.
    pub fn on<'a>(&'a self, source: &'a str) -> NamesOn<'a> {
        NamesOn(Some((self, source)))
    }

    /// What to say of the references that lead nowhere, if there are any.
    pub(super) fn unresolved(&self) -> Option<String> {
        let mut parts = Vec::new(); // bounded: two.
        for (several, reason) in
            [(false, "no block has"), (true, "several blocks have")]
        {
            let mut ids = self.0.iter().filter(|(_, name)| {
                name.references > 0 &&
                    name.blocks != 1 &&
                    (name.blocks > 1) == several
            });
            let Some((first, name)) = ids.next() else {
                continue
            };
            let (count, uses) = ids.fold(
                (1, name.references),
                |(count, uses), (_, name)| (count + 1, uses + name.references),
            );
            parts.push(format!(
                "{uses} to {count} that {reason}, such as {first:?}"
            ));
        }
        (!parts.is_empty()).then(|| {
            format!(
                "References to the id of an MDX component that are plain \
                 text: {}.",
                parts.join("; ")
            )
        })
    }
}

impl NamesOn<'_> {
    /// Where a reference to `id` on this page leads: to the only block of the
    /// site that has it.
    pub(super) fn destination(self, id: &str) -> Option<String> {
        let (names, source) = self.0?;
        let name = names.0.get(id).filter(|name| name.blocks == 1)?;
        let page = name.page.as_deref()?;
        if !anchor::valid(id) || page.contains(['<', '>', '\\']) {
            return None;
        }
        if page == source {
            return Some(format!("#{id}"));
        }
        let shared = source
            .split_inclusive('/')
            .zip(page.split_inclusive('/'))
            .take_while(|(own, other)| own == other && own.ends_with('/'))
            .map(|(own, _)| own.len())
            .sum::<usize>();
        let up = "../".repeat(source[shared..].matches('/').count());
        let page = page[shared..].replace('%', "%25");
        Some(format!("{up}{page}#{id}"))
    }

    /// Whether readers see `id` in a reference somewhere on the site.
    pub(super) fn referenced(self, id: &str) -> bool {
        self.0.is_some_and(|(names, _)| {
            names.0.get(id).is_some_and(|name| name.references > 0)
        })
    }

    pub(super) fn known(self) -> bool { self.0.is_some() }
}

#[cfg(test)]
mod tests {
    use super::{PageNames, SiteNames};

    #[test]
    fn a_reference_leads_to_the_only_block_of_its_name() {
        let mut names = SiteNames::default();
        for (source, blocks, references) in [
            ("a/b/quay.mdx", vec!["B-1", "twice"], vec![
                "B-1", "none",
            ]),
            (
                "a/100%.mdx",
                vec!["twice", "B-2", "not valid"],
                vec!["twice", "none", "not valid"],
            ),
        ] {
            names.add(source, PageNames {
                blocks:     blocks.into_iter().map(Into::into).collect(),
                references: references.into_iter().map(Into::into).collect(),
            });
        }
        for (source, id, expected) in [
            ("a/b/quay.mdx", "B-1", Some("#B-1")),
            ("a/b/quay.mdx", "B-2", Some("../100%25.mdx#B-2")),
            ("a/b/c/d.mdx", "B-1", Some("../quay.mdx#B-1")),
            ("a/bc/d.mdx", "B-1", Some("../b/quay.mdx#B-1")),
            ("index.mdx", "B-1", Some("a/b/quay.mdx#B-1")),
            ("index.mdx", "twice", None),
            ("index.mdx", "none", None),
            ("index.mdx", "not valid", None),
        ] {
            assert_eq!(
                names.on(source).destination(id).as_deref(),
                expected,
                "{id} on {source}"
            );
        }
        assert!(names.on("index.mdx").referenced("B-1"));
        assert!(!names.on("index.mdx").referenced("B-2"));
        assert_eq!(
            names.unresolved().unwrap(),
            "References to the id of an MDX component that are plain text: 2 \
             to 1 that no block has, such as \"none\"; 1 to 1 that several \
             blocks have, such as \"twice\"."
        );
        assert!(SiteNames::default().unresolved().is_none());
    }
}
