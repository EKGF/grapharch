//! The links to the website itself, from its pages and from its definitions.
use {
    super::super::{catalog::Catalog, stated_links::StatedLink},
    anyhow::Result,
    grapharch_core::{diagnostics::SourceLocation, reference::ReferenceForm},
    percent_encoding::percent_decode_str,
    url::Url,
};

/// One link, by where it leads.
pub(super) struct OwnLink {
    /// The address of the website that it is beneath; empty for a website
    /// without one.
    pub(super) base:     String,
    /// Its path there, decoded.
    pub(super) path:     String,
    /// The heading or other anchor that it names, decoded.
    pub(super) fragment: String,
    pub(super) origin:   Origin,
}

/// What has a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// This place of a page.
    Page(SourceLocation),
    /// The header, footer or navigation: what the link is there.
    Definitions(&'static str),
}

impl OwnLink {
    /// Every distinct link: first those of the pages, in the order of the
    /// pages.
    // bounded: the recorded references of the website and its stated links.
    pub(super) fn all(catalog: &Catalog) -> Result<Vec<Self>> {
        let mut links = Vec::new(); // bounded: as the result.
        for link in catalog.recorder.own_site_links()? {
            let (ReferenceForm::Absolute(url) |
            ReferenceForm::SchemeRelative(url)) =
                ReferenceForm::parse(&link.original)
            else {
                continue;
            };
            if let Some((base, path)) = catalog.bases.locate(&url) {
                let origin = Origin::Page(
                    catalog.reference_lines.place(&link.source, &link.original),
                );
                links.push(Self::new(base.as_str(), path, &url, origin));
            }
        }
        for link in catalog.bases.stated.all() {
            links.extend(Self::stated(catalog, &link)?);
        }
        Ok(links)
    }

    fn new(base: &str, path: &str, url: &Url, origin: Origin) -> Self {
        let decode = |text: &str| {
            percent_decode_str(text).decode_utf8_lossy().into_owned()
        };
        Self {
            base: base.to_owned(),
            path: decode(path),
            fragment: decode(url.fragment().unwrap_or_default()),
            origin,
        }
    }

    fn stated(catalog: &Catalog, link: &StatedLink) -> Result<Option<Self>> {
        // Only to take the target apart as a browser does.
        let root = Url::parse("https://grapharch.invalid/")?;
        let url = root.join(&link.target)?;
        let base = catalog.bases.canonical().map_or("", Url::as_str);
        Ok(url.path().strip_prefix('/').map(|path| {
            Self::new(base, path, &url, Origin::Definitions(link.kind))
        }))
    }
}
