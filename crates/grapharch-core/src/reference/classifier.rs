//! The pure classification of one reference against a publication lookup.
use {
    super::{
        form::ReferenceForm,
        kind::{
            Classification,
            ReferenceKind,
            RemoteImageAccess,
            RemoteImageState,
        },
        tables,
    },
    anyhow::Result,
    url::Url,
};

/// A page of the publication, as the lookup reports it.
pub struct LookupPage {
    /// Route relative to the site root, such as `guide/`.
    pub route:  String,
    pub asset:  bool,
    /// The page's own name for the anchor that was asked for, if it has it.
    pub anchor: Option<String>,
}

/// The publication facts the classifier decides against.
pub trait ReferenceLookup {
    /// Resolve a native Rustdoc path when this publication selects Rust Code
    /// pages.
    fn rustdoc(&self, value: &str) -> Classification {
        Classification::broken(format!(
            "unresolved Rustdoc reference {value}: no Rust scope in this \
             publication"
        ))
    }
    /// A semantic link by IRI (target, page, subject or collected image),
    /// already relative to the referring page.
    fn semantic(&self, value: &str) -> Result<Option<String>>;
    /// The page or asset whose documentation-root-relative source or route is
    /// `path`; `anchor` is checked against its headings.
    fn page(&self, path: &str, anchor: Option<&str>) -> Option<LookupPage>;
    /// A local route for a URL beneath this website's own location.
    fn own_site(&self, url: &Url) -> Option<String>;
    /// A sibling website's URL for a repository URL, or a local source.
    fn sibling(&self, url: &Url) -> Option<Result<String>>;
    /// The page documenting the term `url` names, when its namespace is
    /// mapped (`ga:termNamespace` or a vocabulary registry).
    fn term(&self, url: &Url) -> Option<String>;
    /// The forge blob URL of a repository file the page links to.
    fn repository_file(&self, page: &str, link: &str)
    -> Option<Result<String>>;
    /// How the remote image allowlist lets the page use the image at `url`.
    fn remote_image(&self, url: &Url) -> RemoteImageAccess;
}

/// Decides the kind of each reference; never performs I/O. A broken
/// reference is a classification, not an error: the build policy decides
/// what its quality issue does.
pub struct ReferenceClassifier<'a, L: ReferenceLookup> {
    lookup: &'a L,
}

impl<'a, L: ReferenceLookup> ReferenceClassifier<'a, L> {
    pub fn new(lookup: &'a L) -> Self { Self { lookup } }

    /// Classify `value`, written in the page with source `source` and route
    /// `route`. An error is returned only when the lookup itself fails.
    pub fn classify(
        &self,
        value: &str,
        source: &str,
        route: &str,
        image: bool,
    ) -> Result<Classification> {
        // A remote image is decided by the remote image allowlist, not by
        // whether a copy was collected.
        let remote_image = image &&
            Url::parse(value)
                .is_ok_and(|url| matches!(url.scheme(), "http" | "https"));
        let form = ReferenceForm::parse(value);
        if !remote_image &&
            !matches!(form, ReferenceForm::Rustdoc(_)) &&
            let Some(href) = self.lookup.semantic(value)?
        {
            return Ok(Classification::new(ReferenceKind::Page, href));
        }
        let prefix = "../".repeat(route.matches('/').count());
        let classification = match form {
            ReferenceForm::Rustdoc(path) => self.lookup.rustdoc(&path),
            ReferenceForm::FragmentOnly(anchor) => self.anchor(&anchor, source),
            ReferenceForm::Contact(url) => {
                Classification::external(ReferenceKind::External, &url)
            },
            ReferenceForm::OtherScheme(scheme) => {
                Classification::broken(format!(
                    "unsupported {scheme}: reference {value}"
                ))
            },
            ReferenceForm::Absolute(url) |
            ReferenceForm::SchemeRelative(url) => {
                self.absolute(&url, &prefix, image)?
            },
            ReferenceForm::Relative { path, fragment } => {
                self.local(
                    value,
                    &path,
                    fragment.as_deref(),
                    source,
                    &prefix,
                    false,
                )?
            },
            ReferenceForm::RootRelative { path, fragment } => {
                self.local(
                    value,
                    &path,
                    fragment.as_deref(),
                    source,
                    &prefix,
                    true,
                )?
            },
        };
        Ok(classification)
    }

    fn anchor(&self, anchor: &str, source: &str) -> Classification {
        if anchor.is_empty() {
            return Classification::new(ReferenceKind::Anchor, "#".to_owned());
        }
        let found = self
            .lookup
            .page(source, Some(anchor))
            .and_then(|page| page.anchor);
        match found {
            Some(anchor) => {
                Classification::new(ReferenceKind::Anchor, format!("#{anchor}"))
            },
            None => {
                Classification::broken(format!(
                    "unresolved heading #{anchor} in {source}"
                ))
            },
        }
    }

    fn absolute(
        &self,
        url: &Url,
        prefix: &str,
        image: bool,
    ) -> Result<Classification> {
        if image && tables::badge(url) {
            return Ok(Classification::external(
                ReferenceKind::Badge,
                url,
            ));
        }
        if image {
            return Ok(match self.lookup.remote_image(url) {
                RemoteImageAccess::Vendored => {
                    Classification::external(ReferenceKind::Asset, url)
                },
                RemoteImageAccess::Linked => {
                    Classification::external(
                        ReferenceKind::RemoteImage(RemoteImageState::Allowed),
                        url,
                    )
                },
                RemoteImageAccess::Disallowed => {
                    Classification {
                        kind: ReferenceKind::RemoteImage(
                            RemoteImageState::Disallowed,
                        ),
                        href: None,
                    }
                },
            });
        }
        if let Some(local) = self.lookup.own_site(url) {
            return Ok(Classification::new(
                ReferenceKind::OwnSiteAbsolute,
                if prefix.is_empty() && local.is_empty() {
                    "./".to_owned()
                } else {
                    format!("{prefix}{local}")
                },
            ));
        }
        if let Some(href) = self.lookup.sibling(url) {
            return Ok(Classification::new(
                ReferenceKind::SiblingSite,
                href?,
            ));
        }
        if let Some(href) = self.lookup.term(url) {
            return Ok(Classification::new(
                ReferenceKind::SiblingTerm,
                href,
            ));
        }
        if let Some(object) = tables::forge_object(url) {
            return Ok(Classification::external(
                ReferenceKind::ForgeObject(object),
                url,
            ));
        }
        Ok(Classification::external(
            ReferenceKind::External,
            url,
        ))
    }

    fn local(
        &self,
        value: &str,
        path: &str,
        fragment: Option<&str>,
        source: &str,
        prefix: &str,
        root: bool,
    ) -> Result<Classification> {
        let base = if root {
            Url::parse("https://grapharch.invalid/")?
        } else {
            Url::parse(&format!("https://grapharch.invalid/{source}"))?
        };
        let Ok(resolved) = base.join(value.trim_start_matches('/')) else {
            return Ok(Classification::broken(format!(
                "invalid reference {value}"
            )));
        };
        if resolved.host_str() != Some("grapharch.invalid") ||
            resolved.query().is_some()
        {
            return Ok(Classification::broken(format!(
                "unsupported local reference {value}"
            )));
        }
        let target = resolved.path().trim_start_matches('/');
        if path.is_empty() {
            return Ok(self.anchor(fragment.unwrap_or_default(), source));
        }
        if let Some(page) = self.lookup.page(target, fragment) {
            let anchor = match (fragment, &page.anchor) {
                (None, _) => String::new(),
                (Some(""), _) => "#".to_owned(),
                (Some(_), Some(anchor)) => format!("#{anchor}"),
                (Some(_), None) => {
                    return Ok(Classification::broken(format!(
                        "unresolved heading {value} in {target}"
                    )));
                },
            };
            let kind = if page.asset {
                if tables::DIAGRAM_EXTENSIONS
                    .iter()
                    .any(|ext| target.ends_with(&format!(".{ext}")))
                {
                    ReferenceKind::DiagramSource
                } else {
                    ReferenceKind::Asset
                }
            } else {
                ReferenceKind::Page
            };
            return Ok(Classification::new(
                kind,
                format!("{prefix}{}{anchor}", page.route),
            ));
        }
        if !root && let Some(href) = self.lookup.repository_file(source, value)
        {
            return Ok(match href {
                Ok(href) => Classification::new(ReferenceKind::RepoFile, href),
                Err(error) => Classification::broken(format!("{error:#}")),
            });
        }
        Ok(Classification::broken(format!(
            "unresolved documentation link {value} (source {target}); declare \
             ga:sourceLinkBase on the project or build from a repository with \
             a forge remote to link repository files that are not pages"
        )))
    }
}
