//! The links to the website itself, from its pages and from its definitions.
use {
    super::super::{catalog::Catalog, stated_links::StatedLink},
    anyhow::Result,
    grapharch_core::reference::ReferenceForm,
    grapharch_render_engine::later_links::{LinkOrigin, OwnLink},
    percent_encoding::percent_decode_str,
    url::Url,
};

/// Reads the links of one website.
pub(super) struct LinkReader;

impl LinkReader {
    /// Every distinct link: first those of the pages, in the order of the
    /// pages.
    // bounded: the recorded references of the website and its stated links.
    pub(super) fn all(catalog: &Catalog) -> Result<Vec<OwnLink>> {
        let mut links = Vec::new(); // bounded: as the result.
        for link in catalog.recorder.own_site_links()? {
            let (ReferenceForm::Absolute(url) |
            ReferenceForm::SchemeRelative(url)) =
                ReferenceForm::parse(&link.original)
            else {
                continue;
            };
            if let Some((base, path)) = catalog.bases.locate(&url) {
                let origin = LinkOrigin::Page(
                    catalog.reference_lines.place(&link.source, &link.original),
                );
                links.push(Self::link(base.as_str(), path, &url, origin));
            }
        }
        for link in catalog.bases.stated.all() {
            links.extend(Self::stated(catalog, &link)?);
        }
        Ok(links)
    }

    fn link(base: &str, path: &str, url: &Url, origin: LinkOrigin) -> OwnLink {
        let decode = |text: &str| {
            percent_decode_str(text).decode_utf8_lossy().into_owned()
        };
        OwnLink {
            base: base.to_owned(),
            path: decode(path),
            fragment: decode(url.fragment().unwrap_or_default()),
            origin,
        }
    }

    fn stated(catalog: &Catalog, link: &StatedLink) -> Result<Option<OwnLink>> {
        // Only to take the target apart as a browser does.
        let root = Url::parse("https://grapharch.invalid/")?;
        let url = root.join(&link.target)?;
        let base = catalog.bases.canonical().map_or("", Url::as_str);
        Ok(url.path().strip_prefix('/').map(|path| {
            Self::link(
                base,
                path,
                &url,
                LinkOrigin::Definitions(link.kind.into()),
            )
        }))
    }
}
