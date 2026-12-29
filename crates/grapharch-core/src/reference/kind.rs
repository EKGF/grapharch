//! What a reference points at, and the href a renderer writes for it.
use {
    crate::diagnostics::{Diagnostic, Severity, SourceLocation},
    url::Url,
};

/// A forge object a URL names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgeObject {
    Issue,
    PullRequest,
    Commit,
    Release,
    Discussion,
}

/// Whether the remote image allowlist (`ga:remoteImageSource`) allows a
/// remote image's host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteImageState {
    /// Linked at its source URL.
    Allowed,
    /// Not loaded; a typed warning, and an error in strict builds.
    Disallowed,
}

/// How a publication may use a remote image, as its lookup decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteImageAccess {
    /// The host is not on the allowlist.
    Disallowed,
    /// Allowed and delivered from its source URL.
    Linked,
    /// Allowed and delivered from the website's own copy.
    Vendored,
}

/// The classified target of one reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReferenceKind {
    /// A page of this publication, with an optional validated anchor.
    Page,
    /// A heading of the referring page.
    Anchor,
    /// A collected asset, such as an image or a downloadable file.
    Asset,
    /// The source of a rendered diagram.
    DiagramSource,
    /// A repository file that is not a page: its forge blob at the commit.
    RepoFile,
    /// An issue, pull request, commit, release or discussion on a forge.
    ForgeObject(ForgeObject),
    /// A page of a registered sibling website.
    SiblingSite,
    /// A term documented elsewhere, at the page its namespace maps to.
    SiblingTerm,
    /// An absolute URL beneath this site's own location, made relative.
    OwnSiteAbsolute,
    /// A status badge image; fetched never, so it can never fail a build.
    Badge,
    /// A remote image, from a host the allowlist allows or not.
    RemoteImage(RemoteImageState),
    /// Any other external location.
    External,
    /// An item of source code that exists but has no page in this
    /// publication, and why.
    Undocumented(String),
    /// An item of source code that is not in scope where the reference is
    /// written, and what to write instead. It is linked when only one item
    /// can be meant.
    OutOfScope(String),
    /// A reference that resolves to nothing.
    Broken(String),
}

impl ReferenceKind {
    /// Whether the reference leads somewhere else as it is written, and
    /// nobody has to look at it.
    pub fn only_leads_on(&self) -> bool {
        matches!(
            self,
            Self::Page |
                Self::Anchor |
                Self::SiblingSite |
                Self::SiblingTerm |
                Self::External
        )
    }

    /// The kind's local name in the GraphArch vocabulary.
    pub(crate) fn term(&self) -> &'static str {
        match self {
            Self::Page => "PageLink",
            Self::Anchor => "AnchorLink",
            Self::Asset => "AssetLink",
            Self::DiagramSource => "DiagramSourceLink",
            Self::RepoFile => "RepositoryFileLink",
            Self::ForgeObject(_) => "ForgeObjectLink",
            Self::SiblingSite => "SiblingSiteLink",
            Self::SiblingTerm => "SiblingTermLink",
            Self::OwnSiteAbsolute => "OwnSiteLink",
            Self::Badge => "BadgeLink",
            Self::RemoteImage(RemoteImageState::Allowed) => "RemoteImageLink",
            Self::RemoteImage(RemoteImageState::Disallowed) => {
                "DisallowedRemoteImage"
            },
            Self::External => "ExternalLink",
            Self::Undocumented(_) => "UndocumentedItemLink",
            Self::OutOfScope(_) => "OutOfScopeItemLink",
            Self::Broken(_) => "BrokenLink",
        }
    }
}

/// A decision: the kind and, unless broken, the href to render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Classification {
    pub kind: ReferenceKind,
    /// Relative to the referring page, or absolute for external kinds.
    pub href: Option<String>,
}

impl Classification {
    pub fn new(kind: ReferenceKind, href: impl Into<String>) -> Self {
        Self { kind, href: Some(href.into()) }
    }

    pub(crate) fn external(kind: ReferenceKind, url: &Url) -> Self {
        Self::new(kind, url.as_str())
    }

    /// A reference to an item without a page, for this `reason`.
    pub fn undocumented(reason: impl Into<String>) -> Self {
        Self {
            kind: ReferenceKind::Undocumented(reason.into()),
            href: None,
        }
    }

    /// A reference to an item that is not in scope, for this `reason`, with
    /// the page of the only one it can mean.
    pub fn out_of_scope(
        reason: impl Into<String>,
        href: Option<String>,
    ) -> Self {
        Self {
            kind: ReferenceKind::OutOfScope(reason.into()),
            href,
        }
    }

    pub fn broken(reason: impl Into<String>) -> Self {
        Self {
            kind: ReferenceKind::Broken(reason.into()),
            href: None,
        }
    }

    /// The quality issue of a reference `original` written in the page with
    /// source `source`, if this classification is one: a reference without a
    /// destination renders as text, a disallowed remote image as its
    /// alternative text.
    pub fn issue(
        &self,
        original: &str,
        place: SourceLocation,
    ) -> Option<Diagnostic> {
        let (severity, code, message, fix) = match &self.kind {
            ReferenceKind::Undocumented(reason) => {
                (
                    Severity::Info,
                    "undocumented-item-reference",
                    format!("{reason}; the link is rendered as text"),
                    "Write the name as code rather than as a link, or link to \
                     an item that has a page",
                )
            },
            ReferenceKind::OutOfScope(reason) => {
                (
                    Severity::Warning,
                    "item-not-in-scope",
                    reason.clone(),
                    "Write the whole path of the item, or import it where the \
                     comment is",
                )
            },
            ReferenceKind::Broken(reason) => {
                (
                    Severity::Error,
                    "unresolved-reference",
                    format!("{reason}; the link is rendered as text"),
                    "Point the link at a page, heading or file this \
                     publication contains, or remove it",
                )
            },
            ReferenceKind::RemoteImage(RemoteImageState::Disallowed) => {
                (
                    Severity::Error,
                    "remote-image-disallowed",
                    format!(
                        "remote image {original} is from a host not on the \
                         ga:remoteImageSource allowlist; its alternative text \
                         is shown instead"
                    ),
                    "Add the host to ga:remoteImageSource, or store the image \
                     beside the page",
                )
            },
            _ => return None,
        };
        // The item that has the comment is told by the message.
        let original = original
            .split_once("?scope=")
            .map_or(original, |(reference, _)| reference);
        Some(
            Diagnostic::new(severity, code, message, original)
                .at(place)
                .suggest(fix),
        )
    }
}
