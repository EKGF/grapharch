//! Items of crates that a repository has no source of, and where their
//! documentation is.
use {super::lookup::TOOLCHAIN, url::Url};

/// An item of the toolchain or of a dependency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalItem {
    /// The crate of the repository whose source names it.
    root:    String,
    krate:   String,
    /// Its path within the crate, which is empty for the crate itself.
    path:    String,
    kind:    Option<String>,
    /// Whether the source names it, and not only a glob import that can bring
    /// it.
    certain: bool,
}

impl ExternalItem {
    /// Where the toolchain is documented.
    const TOOLCHAIN_DOCS: &str = "https://doc.rust-lang.org/";

    pub(super) fn new(root: &str, krate: &str, path: &str) -> Self {
        Self {
            root:    root.to_owned(),
            krate:   krate.to_owned(),
            path:    path.to_owned(),
            kind:    None,
            certain: true,
        }
    }

    pub(super) fn supposed(self) -> Self { Self { certain: false, ..self } }

    pub(super) fn of_kind(self, kind: Option<String>) -> Self {
        Self { kind, ..self }
    }

    pub(super) fn is_certain(&self) -> bool { self.certain }

    /// The crate of the repository that depends on [`Self::krate`].
    pub fn root(&self) -> &str { &self.root }

    /// The crate, as the source names it.
    pub fn krate(&self) -> &str { &self.krate }

    /// The page of the item, given that of its crate when it is a dependency.
    ///
    /// The path does not tell what kind of item it is, or which module has it
    /// when the crate exports it again, and both are part of the address. So
    /// this is a search that opens its first result.
    pub fn page(&self, documentation: Option<&Url>) -> Option<Url> {
        if !self.certain {
            return None
        }
        let mut page = if TOOLCHAIN.contains(&self.krate.as_str()) {
            Url::parse(Self::TOOLCHAIN_DOCS)
                .and_then(|docs| docs.join(&format!("{}/", self.krate)))
                .ok()?
        } else {
            documentation?.clone()
        };
        if !self.path.is_empty() {
            let search = match self.filter() {
                Some(filter) => format!("{filter}:{}", self.path),
                None => self.path.clone(),
            };
            page.query_pairs_mut()
                .append_pair("search", &search)
                .append_pair("go_to_first", "true");
        }
        Some(page)
    }

    /// The kind of item to search for, when the reference tells.
    fn filter(&self) -> Option<&str> {
        match self.kind.as_deref() {
            Some(kind @ ("macro" | "struct" | "enum" | "trait")) => Some(kind),
            Some("module") => Some("mod"),
            // A primitive type shares its name with a module.
            None if self.krate == "std" &&
                !self.path.contains("::") &&
                self.path.starts_with(char::is_lowercase) &&
                crate::rustdoc::scope::lookup::is_prelude(&self.path) =>
            {
                Some("primitive")
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_found_by_the_path_of_the_item() {
        let sea = Url::parse("https://docs.rs/sea/1.2.0/sea/").unwrap();
        for (item, page) in [
            (ExternalItem::new("root", "sea", ""), "https://docs.rs/sea/1.2.0/sea/"),
            (
                ExternalItem::new("root", "sea", "wave::Wave"),
                "https://docs.rs/sea/1.2.0/sea/?search=wave%3A%3AWave&\
                 go_to_first=true",
            ),
            (
                ExternalItem::new("root", "sea", "splash").of_kind(Some("macro".into())),
                "https://docs.rs/sea/1.2.0/sea/?search=macro%3Asplash&\
                 go_to_first=true",
            ),
            (
                ExternalItem::new("root", "std", "u32"),
                "https://doc.rust-lang.org/std/?search=primitive%3Au32&\
                 go_to_first=true",
            ),
        ] {
            assert_eq!(
                item.page(Some(&sea)).as_ref().map(Url::as_str),
                Some(page)
            );
        }
        let wave = ExternalItem::new("root", "sea", "Wave");
        assert_eq!(wave.page(None), None, "the version is not known");
        assert_eq!(wave.supposed().page(Some(&sea)), None);
    }
}
