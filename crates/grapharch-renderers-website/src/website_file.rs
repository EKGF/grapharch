//! The files that a website writes at fixed addresses, which no page can have.
use {
    crate::page_parts,
    grapharch_core::reference::RECORD_FILE,
    grapharch_render_engine::{diagram_notes, social_card},
    grapharch_renderers_ontology_formats::DownloadFormat,
};

/// A file that a website may write itself, by its address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebsiteFile(String);

impl WebsiteFile {
    // The other files are in `named`.
    const FIXED: [&str; 19] = [
        "style.css",
        ".nojekyll",
        "404.html",
        "brand/lucide-license.txt",
        "brand/notice.txt",
        "brand/ofl.txt",
        "brand/roboto.ttf",
        "grapharch-icon-licenses.txt",
        "grapharch.js",
        "manifest.yaml",
        "provenance.html",
        "publication-versions.json",
        "quality-issues.html",
        "robots.txt",
        "search-index.json",
        "search.js",
        "sidebar-resize.js",
        "sitemap.xml",
        diagram_notes::ROUTE,
    ];

    /// The file of the website that a page at `route` would replace: a page
    /// is a folder, and no file system holds both. Upper and lower case are
    /// the same in some of them.
    pub fn at(route: &str) -> Option<Self> {
        let route = route.to_ascii_lowercase();
        if social_card::owns(&route) || page_parts::owns(&route) {
            return Some(Self(
                route.split('/').next().unwrap_or_default().into(),
            ));
        }
        route
            .match_indices('/')
            .map(|(end, _)| &route[..end])
            .find(|path| Self::named(path))
            .map(|path| Self(path.to_owned()))
    }

    fn named(path: &str) -> bool {
        Self::generated(path) || path.rsplit('/').next() == Some("index.html")
    }

    /// Whether the website may write a file of its own at `path`, other than
    /// a page.
    pub(crate) fn generated(path: &str) -> bool {
        let quality_report = path
            .strip_prefix("quality-issues-")
            .is_some_and(|rest| rest.ends_with(".html") && !rest.contains('/'));
        Self::FIXED.contains(&path) ||
            path == RECORD_FILE ||
            path == crate::catalog::TOP_PAGES.route() ||
            quality_report
    }

    /// The addresses, in lower case, of the files that the page of the
    /// ontology in `source` may publish beside itself at `address`.
    pub fn downloads(address: &str, source: &str) -> Vec<String> {
        let source = source.to_ascii_lowercase();
        let name = source.rsplit('/').next().unwrap_or_default();
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        let address = address.to_ascii_lowercase();
        // bounded: the original and one file per download format.
        DownloadFormat::ALL
            .into_iter()
            .map(|format| format!("{address}{stem}.{}", format.extension()))
            .chain([format!("{address}{name}")])
            .collect()
    }

    /// The address of the file, in lower case.
    pub fn path(&self) -> &str { &self.0 }
}

#[cfg(test)]
mod tests {
    use super::WebsiteFile;

    #[test]
    fn a_page_cannot_be_a_folder_with_the_name_of_a_file() {
        for (route, file) in [
            ("style.css/", "style.css"),
            ("Search.js/more/", "search.js"),
            ("quay/index.html/", "quay/index.html"),
            (
                "quality-issues-data.html/",
                "quality-issues-data.html",
            ),
            ("brand/NOTICE.txt/", "brand/notice.txt"),
            ("references.nq/", "references.nq"),
            ("social-cards/", "social-cards"),
            ("GraphArch-Parts/more/", "grapharch-parts"),
            ("grapharch.js/", "grapharch.js"),
        ] {
            assert_eq!(WebsiteFile::at(route).unwrap().path(), file);
        }
        for route in ["", "brand/", "docs/style.css/", "node.js/", "search/"] {
            assert_eq!(WebsiteFile::at(route), None, "{route}");
        }
    }
}
