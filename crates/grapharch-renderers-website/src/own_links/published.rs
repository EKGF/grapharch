//! Everything a build publishes, as a reader reaches it.
use {super::super::website_file::WebsiteFile, std::collections::HashSet};

/// What is at an address of the website.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// A file, by its path below the website's root.
    File(String),
    /// Another address of the website, or of another one.
    Redirect,
    /// Nothing. This is the first part of the path that does not exist: a
    /// folder with a slash at its end, or a file.
    Missing(String),
}

/// The files and redirects of one website.
#[derive(Debug, Default)]
pub(super) struct Published<'a> {
    // bounded: the files of the website.
    files:     HashSet<&'a str>,
    // bounded: the declared redirects.
    redirects: HashSet<&'a str>,
    /// Every folder that holds one of them, with a slash at its end.
    // bounded: the folders of the website.
    folders: HashSet<&'a str>,
}

impl<'a> Published<'a> {
    pub(super) fn new(
        files: impl Iterator<Item = &'a str>,
        redirects: impl Iterator<Item = &'a str>,
    ) -> Self {
        let mut published = Self::default();
        for file in files {
            published.hold(file);
            published.files.insert(file);
        }
        for route in redirects {
            published.hold(route);
            published.redirects.insert(route);
        }
        published
    }

    fn hold(&mut self, path: &'a str) {
        self.folders
            .extend(path.match_indices('/').map(|(end, _)| &path[..=end]));
    }

    /// What a static host serves at `path`, below the website's root: the
    /// index of a folder, also without the slash, and a page without its
    /// extension.
    pub(super) fn at(&self, path: &str) -> Place {
        let names = if path.is_empty() || path.ends_with('/') {
            vec![format!("{path}index.html")]
        } else {
            vec![
                path.to_owned(),
                format!("{path}/index.html"),
                format!("{path}.html"),
            ]
        };
        if let Some(file) = names.into_iter().find(|name| {
            self.files.contains(name.as_str()) || WebsiteFile::generated(name)
        }) {
            return Place::File(file);
        }
        let folder = path.strip_suffix("index.html").unwrap_or(path);
        if self.redirects.contains(folder) ||
            self.redirects.contains(format!("{folder}/").as_str())
        {
            return Place::Redirect;
        }
        let missing = path
            .match_indices('/')
            .map(|(end, _)| &path[..=end])
            .find(|folder| !self.folders.contains(folder))
            .unwrap_or(path);
        Place::Missing(missing.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{Place, Published};

    #[test]
    fn an_address_is_found_as_a_host_serves_it() {
        let published = Published::new(
            [
                "index.html",
                "quay/index.html",
                "quay/map.svg",
                "tides.html",
            ]
            .into_iter(),
            ["old/quay/"].into_iter(),
        );
        for (path, file) in [
            ("", "index.html"),
            ("quay", "quay/index.html"),
            ("quay/", "quay/index.html"),
            ("quay/index.html", "quay/index.html"),
            ("quay/map.svg", "quay/map.svg"),
            ("tides", "tides.html"),
            ("provenance.html", "provenance.html"),
        ] {
            assert_eq!(
                published.at(path),
                Place::File(file.to_owned()),
                "{path}"
            );
        }
        for path in ["old/quay", "old/quay/", "old/quay/index.html"] {
            assert_eq!(published.at(path), Place::Redirect, "{path}");
        }
        for (path, missing) in [
            ("gallery/red/", "gallery/"),
            ("gallery/red/boat.pdf", "gallery/"),
            ("quay/red/boat.pdf", "quay/red/"),
            ("quay/boat.pdf", "quay/boat.pdf"),
            ("old/", "old/"),
            ("gallery", "gallery"),
        ] {
            assert_eq!(
                published.at(path),
                Place::Missing(missing.to_owned()),
                "{path}"
            );
        }
    }
}
