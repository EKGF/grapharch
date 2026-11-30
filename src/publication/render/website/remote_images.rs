//! How a page uses a remote Markdown image, decided by the reference
//! classifier from the profile's remote image allowlist: linked at its source
//! URL, served from the website's own copy, or not loaded at all.
use {
    super::catalog::{Catalog, Page},
    crate::publication::reference::{
        ReferenceClassifier,
        ReferenceKind,
        RemoteImageState,
    },
    anyhow::Result,
};

/// What the page renders for one image.
pub(super) enum RemoteImageUse {
    /// Not a remote image, or a vendored one: the collected asset.
    Collected,
    /// An allowed remote image, linked at this URL with its query.
    Linked(String),
    /// Not loaded: its alternative text remains.
    Omitted,
}

impl RemoteImageUse {
    pub(super) fn decide(
        value: &str,
        page: &Page,
        catalog: &Catalog,
    ) -> Result<Self> {
        let Ok(url) = url::Url::parse(value) else {
            return Ok(Self::Collected);
        };
        if !matches!(url.scheme(), "http" | "https") ||
            crate::publication::reference::is_badge(&url)
        {
            return Ok(Self::Collected);
        }
        let lookup = super::reference_lookup::PageLookup { page, catalog };
        let classification = ReferenceClassifier::new(
            &lookup,
            catalog.link_policy,
        )
        .classify(value, &page.source, &page.route, true)?;
        catalog
            .recorder
            .record(&page.source, value, &classification)?;
        Ok(match classification.kind {
            ReferenceKind::RemoteImage(RemoteImageState::Allowed) => {
                Self::Linked(
                    classification.href.unwrap_or_else(|| value.to_owned()),
                )
            },
            ReferenceKind::RemoteImage(RemoteImageState::Disallowed) => {
                tracing::warn!(
                    code = "remote-image-disallowed",
                    "{}: remote image {value} is not loaded; its host is not \
                     on the ga:remoteImageSource allowlist",
                    page.source
                );
                Self::Omitted
            },
            ReferenceKind::Asset if !Self::collected(value, page, catalog) => {
                tracing::warn!(
                    code = "remote-image-unavailable",
                    "{}: remote image {value} is not loaded; it was not \
                     fetched or cached",
                    page.source
                );
                Self::Omitted
            },
            _ => Self::Collected,
        })
    }

    /// The href of a remote image used outside Markdown, such as a hero
    /// background: its URL, its served copy, or none when not loaded.
    pub(super) fn href(
        value: &str,
        page: &Page,
        catalog: &Catalog,
        prefix: &str,
    ) -> Result<Option<String>> {
        Ok(match Self::decide(value, page, catalog)? {
            Self::Linked(href) => Some(href),
            Self::Omitted => None,
            Self::Collected => {
                catalog
                    .references
                    .get(&(page.id.as_str().into(), value.to_owned()))
                    .and_then(|(_, _, id)| id.as_ref())
                    .and_then(|id| catalog.pages.get(id))
                    .map(|asset| format!("{prefix}{}", asset.route))
            },
        })
    }

    /// Whether the vendored copy of `value` was collected.
    fn collected(value: &str, page: &Page, catalog: &Catalog) -> bool {
        catalog
            .references
            .get(&(page.id.as_str().into(), value.to_owned()))
            .and_then(|(_, _, id)| id.as_ref())
            .is_some_and(|id| catalog.pages.contains_key(id))
    }
}
