//! Everything a build publishes, as a reader reaches it.
use {super::super::website_file::WebsiteFile, std::collections::HashSet};

/// What is at an address of the website.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// A file, by its path below the website's root.
    File(String),
    /// Another address of the website, or of another one.
    Redirect,
    /// An output that the build writes after the website, such as a
    /// specification, or something in it.
    Planned,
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
    /// The outputs that are written after the website: files, and folders
    /// with a slash at their end.
    // bounded: the build's outputs.
    planned: HashSet<&'a str>,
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

    /// Add the `outputs` of the build that are not among the files yet.
    pub(super) fn plan(&mut self, outputs: impl Iterator<Item = &'a str>) {
        for output in outputs {
            let written = if output.ends_with('/') {
                self.files.contains(format!("{output}index.html").as_str())
            } else {
                self.files.contains(output)
            };
            if !written {
                self.hold(output);
                self.planned.insert(output);
            }
        }
    }

    /// Whether `path` is a planned output, or in one.
    fn is_planned(&self, path: &str) -> bool {
        self.planned.contains(path) ||
            self.planned.contains(format!("{path}/").as_str()) ||
            path.match_indices('/')
                .any(|(end, _)| self.planned.contains(&path[..=end]))
    }

    fn hold(&mut self, path: &'a str) {
        self.folders
            .extend(path.match_indices('/').map(|(end, _)| &path[..=end]));
    }

    /// The files that a static host looks for at `path`, below the website's
    /// root: the index of a folder, also without the slash, and a page without
    /// its extension.
    // bounded: three.
    pub(super) fn names(path: &str) -> Vec<String> {
        if path.is_empty() || path.ends_with('/') {
            return vec![format!("{path}index.html")];
        }
        vec![
            path.to_owned(),
            format!("{path}/index.html"),
            format!("{path}.html"),
        ]
    }

    /// What a static host serves at `path`.
    pub(super) fn at(&self, path: &str) -> Place {
        if let Some(file) = Self::names(path).into_iter().find(|name| {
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
        if self.is_planned(path) {
            return Place::Planned;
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
    fn what_is_written_after_the_website_is_planned() {
        let mut published = Published::new(
            ["index.html", "data/quay/index.html"].into_iter(),
            std::iter::empty(),
        );
        published.plan(
            ["spec/quay/", "model/topic/", "pdf/quay.pdf", "data/quay/"]
                .into_iter(),
        );
        for path in [
            "spec/quay",
            "spec/quay/",
            "spec/quay/boats/",
            "model/topic/",
            "model/topic/boats/",
            "pdf/quay.pdf",
        ] {
            assert_eq!(published.at(path), Place::Planned, "{path}");
        }
        for (path, missing) in [
            ("spec/", "spec/"),
            ("model/", "model/"),
            ("spec/boat/red/", "spec/boat/"),
            ("spec/quays/", "spec/quays/"),
            ("pdf/boat.pdf", "pdf/boat.pdf"),
            // The website has this folder, so what it lacks is known.
            ("data/quay/boat/", "data/quay/boat/"),
        ] {
            assert_eq!(
                published.at(path),
                Place::Missing(missing.to_owned()),
                "{path}"
            );
        }
    }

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
