//! The frontmatter that a build reads before it collects the pages.
use {
    anyhow::{Result, ensure},
    grapharch_core::publication_url::PublicationUrl,
    grapharch_yaml::Value,
    oxrdf::NamedNode,
    serde::Deserialize,
    std::path::Path,
    tokio::io::{AsyncRead, AsyncReadExt},
};

/// Most bytes read to find a page's frontmatter.
const MAX_FRONTMATTER: usize = 64 * 1024;

/// The start of one page: its address, and what it states about the website
/// with `grapharch: site:`.
#[derive(Default, Deserialize)]
pub struct PageHead {
    permalink:   Option<String>,
    #[serde(default)]
    grapharch:   Option<Hints>,
    /// What the page states with `subject`, `fragment` and `fragments`.
    // bounded: one page's frontmatter.
    #[serde(skip)]
    identifiers: Vec<StatedIdentifier>,
}

/// An identifier in the frontmatter of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StatedIdentifier {
    pub(crate) iri:  NamedNode,
    /// The line of the file that states it.
    pub(crate) line: Option<u32>,
}

#[derive(Default, Deserialize)]
struct Hints {
    site:      Option<Value>,
    subject:   Option<Value>,
    fragment:  Option<Value>,
    fragments: Option<Value>,
}

impl Hints {
    /// The identifiers in `frontmatter`, which these hints are from. One that
    /// is no IRI is the page's collector's to report.
    fn identifiers(&self, frontmatter: &str) -> Vec<StatedIdentifier> {
        let sections = self
            .fragments
            .as_ref()
            .and_then(Value::as_mapping)
            .into_iter()
            .flat_map(|sections| sections.iter().map(|(_, iri)| iri));
        self.subject
            .iter()
            .chain(&self.fragment)
            .chain(sections)
            .filter_map(Value::as_str)
            .filter_map(|text| {
                Some(StatedIdentifier {
                    iri:  NamedNode::new(text).ok()?,
                    line: Self::line(frontmatter, text),
                })
            })
            .collect() // bounded: one page's frontmatter.
    }

    /// The line of the file on which its frontmatter has the value `text`.
    fn line(frontmatter: &str, text: &str) -> Option<u32> {
        let index = frontmatter.lines().position(|line| {
            line.split([' ', '\'', '"', ',', '{', '}', '\t'])
                .any(|word| word == text)
        })?;
        // The line before the frontmatter has its three hyphens.
        u32::try_from(index).ok()?.checked_add(2)
    }
}

/// What the home page states about the website.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiteFrontmatter {
    pub title:   Option<String>,
    /// Its public address.
    pub url:     Option<PublicationUrl>,
    /// Files and directories that are left out.
    // bounded: one page's frontmatter.
    pub exclude: Vec<Exclusion>,
}

/// One value of `exclude`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exclusion {
    /// An exact file or directory, relative to the source directory.
    Path(String),
    /// A glob, such as `**/NOTES.md`, or a directory, such as `drafts/`.
    Pattern(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stated {
    title:   Option<String>,
    url:     Option<String>,
    exclude: Option<Excluded>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Excluded {
    One(String),
    Several(Vec<String>),
}

impl PageHead {
    /// The frontmatter of the page at `path`. One that is no valid YAML says
    /// nothing here; the page's collector reports it.
    pub async fn read(path: &Path) -> Result<Self> {
        Self::read_from(async_fs_io::AsyncFile::open(path).await?).await
    }

    async fn read_from(source: impl AsyncRead + Unpin) -> Result<Self> {
        // bounded: only the documented frontmatter prefix, never the body.
        let mut bytes = Vec::new();
        source
            .take(MAX_FRONTMATTER as u64)
            .read_to_end(&mut bytes)
            .await?;
        let text = String::from_utf8_lossy(&bytes);
        let Some(rest) = text
            .strip_prefix("---\n")
            .or_else(|| text.strip_prefix("---\r\n"))
        else {
            return Ok(Self::default());
        };
        let Some(end) = rest.find("\n---") else {
            return Ok(Self::default())
        };
        let frontmatter = &rest[..end];
        let mut head: Self = super::frontmatter::Frontmatter::read(frontmatter)
            .map(|read| read.value)
            .unwrap_or_default();
        if let Some(hints) = &head.grapharch {
            head.identifiers = hints.identifiers(frontmatter);
        }
        Ok(head)
    }

    /// The address that the page asks for.
    pub fn permalink(&self) -> Option<&str> { self.permalink.as_deref() }

    /// Whether the page asks to be the home page.
    pub fn claims_root(&self) -> bool {
        self.permalink()
            .is_some_and(|permalink| permalink.trim_matches('/').is_empty())
    }

    pub(crate) fn identifiers(&self) -> &[StatedIdentifier] {
        &self.identifiers
    }

    /// What the page states about the website, when it states something.
    pub fn site(&self) -> Option<Result<SiteFrontmatter>> {
        let site = self.grapharch.as_ref()?.site.as_ref()?;
        Some(SiteFrontmatter::of(site))
    }
}

impl SiteFrontmatter {
    fn of(value: &Value) -> Result<Self> {
        let stated: Stated =
            grapharch_yaml::from_str(&grapharch_yaml::to_string(value)?)?;
        let exclude = match stated.exclude {
            None => Vec::new(),
            Some(Excluded::One(value)) => vec![value],
            Some(Excluded::Several(values)) => values,
        };
        ensure!(
            stated.title.as_ref().is_none_or(|t| !t.trim().is_empty()),
            "title is empty"
        );
        Ok(Self {
            title:   stated.title,
            url:     stated
                .url
                .as_deref()
                .map(PublicationUrl::try_new)
                .transpose()?,
            exclude: exclude.into_iter().map(Exclusion::of).collect(), /* bounded: `exclude`. */
        })
    }
}

impl Exclusion {
    fn of(value: String) -> Self {
        if value.ends_with('/') || value.contains(['*', '?', '[', '{']) {
            Self::Pattern(value)
        } else {
            Self::Path(value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn head(text: &str) -> PageHead {
        PageHead::read_from(text.as_bytes()).await.unwrap()
    }

    #[tokio::test]
    async fn a_head_does_not_read_beyond_the_frontmatter_budget() {
        // bounded: a fixture just beyond the documented frontmatter budget.
        let mut bytes = b"---\npermalink: /\n---\n# Home\n".to_vec();
        bytes.resize(MAX_FRONTMATTER + 4096, b'x');
        let mut source = std::io::Cursor::new(bytes);
        assert!(
            PageHead::read_from(&mut source)
                .await
                .unwrap()
                .claims_root()
        );
        assert_eq!(source.position(), MAX_FRONTMATTER as u64);
    }

    #[tokio::test]
    async fn a_page_states_what_it_wants_of_the_website() {
        let page = head(
            "---\ngrapharch:\n  site:\n    title: Harbour\n    url: \
             https://example.org/harbour/\n    exclude: [drafts, \
             \"**/NOTES.md\", old/]\n---\n",
        )
        .await;
        assert_eq!(page.site().unwrap().unwrap(), SiteFrontmatter {
            title:   Some("Harbour".to_owned()),
            url:     Some(
                PublicationUrl::try_new("https://example.org/harbour/")
                    .unwrap()
            ),
            exclude: vec![
                Exclusion::Path("drafts".to_owned()),
                Exclusion::Pattern("**/NOTES.md".to_owned()),
                Exclusion::Pattern("old/".to_owned()),
            ],
        });
        let one =
            head("---\ngrapharch:\n  site:\n    exclude: drafts\n---\n").await;
        assert_eq!(one.site().unwrap().unwrap().exclude, [
            Exclusion::Path("drafts".to_owned())
        ]);
    }

    #[tokio::test]
    async fn a_mistake_is_an_error_and_other_pages_say_nothing() {
        for wrong in [
            "titel: Harbour",
            "title: ''",
            "url: harbour",
            "url: https://keeper:secret@example.org/",
            "exclude: {a: b}",
        ] {
            let page = head(&format!(
                "---\ngrapharch:\n  site:\n    {wrong}\n---\n"
            ))
            .await;
            assert!(page.site().unwrap().is_err(), "{wrong}");
        }
        for none in [
            "# Harbour\n",
            "---\ntitle: Harbour\n---\n",
            "---\ngrapharch:\n  subject: urn:a\n---\n",
            "---\nunterminated: [\n",
        ] {
            assert!(head(none).await.site().is_none(), "{none}");
        }
    }
}
