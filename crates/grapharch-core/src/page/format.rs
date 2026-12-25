//! The file formats in which authors write pages.
use std::path::Path;

/// How the source of a page is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PageFormat {
    Markdown,
    /// Markdown with JSX components.
    Mdx,
}

impl PageFormat {
    const ALL: [Self; 2] = [Self::Markdown, Self::Mdx];

    fn suffix(self) -> &'static str {
        match self {
            Self::Markdown => ".md",
            Self::Mdx => ".mdx",
        }
    }

    /// The format of the page at `path`, unless it is no page.
    pub fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        Self::ALL
            .into_iter()
            .find(|format| &format.suffix()[1..] == extension)
    }

    /// `source`, a path with `/` separators, without the extension of a page.
    pub fn stem(source: &str) -> Option<&str> {
        Self::ALL
            .iter()
            .find_map(|format| source.strip_suffix(format.suffix()))
    }
}

#[cfg(test)]
mod tests {
    use {super::PageFormat, crate::page::route, std::path::Path};

    #[test]
    fn both_formats_have_the_same_route() {
        for (source, expected) in [
            ("index", ""),
            ("README", ""),
            ("quay/index", "quay/"),
            ("quay/README", "quay/"),
            ("quay/north.v2", "quay/north.v2/"),
        ] {
            for extension in ["md", "mdx"] {
                let path = format!("{source}.{extension}");
                assert_eq!(route(&path, None).unwrap(), expected);
                assert_eq!(PageFormat::stem(&path), Some(source));
            }
        }
        assert_eq!(
            PageFormat::of(Path::new("a.mdx")),
            Some(PageFormat::Mdx)
        );
        assert_eq!(PageFormat::of(Path::new("a.txt")), None);
        assert!(route("quay.mdxx", None).is_err());
    }
}
