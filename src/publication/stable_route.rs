//! The stable route scheme of Data pages and term anchors, a compatibility
//! promise documented in `docs/usage/site-sections.md#stable-routes`.
//!
//! - A page named by an IRI, an ontology or a SKOS concept scheme, is routed by
//!   that IRI's slug, [`IriSlug`].
//! - Any other file page mirrors the file's path: [`SourcePath`].
//! - A term is anchored on its page by its IRI's local name: [`TermAnchor`].
//!
//! Every encoding is injective, escaping other bytes as `~hh`, so two
//! distinct inputs never share a route.
use {
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::collections::{BTreeMap, BTreeSet},
};

/// The Data subsection that routes ontology pages.
pub(crate) const ONTOLOGIES: &str = "data/ontologies/";
/// The Data subsection that routes concept scheme pages.
pub(crate) const TAXONOMIES: &str = "data/taxonomies/";

/// Escape one segment: `[A-Za-z0-9._-]` kept, every other byte as `~hh`, a
/// segment of only dots with its first dot escaped and an empty segment as
/// `~`, so the result is a valid, nonempty route segment.
fn segment(value: &str, route: &mut String) {
    if value.is_empty() {
        route.push('~');
        return;
    }
    let dots = value.bytes().all(|byte| byte == b'.');
    for (index, byte) in value.bytes().enumerate() {
        if (byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')) &&
            !(dots && index == 0)
        {
            route.push(char::from(byte));
        } else {
            route.push_str(&format!("~{byte:02x}"));
        }
    }
}

/// The slug of an ontology or concept scheme: one route segment, and one
/// file name stem, derived from its IRI alone. `https://example.org/a/b#`
/// becomes `example.org_a_b`: an `http` or `https` scheme is dropped, one
/// trailing `/` or `#` is ignored (so `…/core#`, `…/core/` and `…/core`
/// share a slug), each `/` becomes `_`, and every other byte outside
/// `[A-Za-z0-9.-]`, `_` included, is escaped as `~hh`, so distinct IRIs
/// keep distinct slugs. Any other scheme stays, its `:` escaped.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct IriSlug(String);

impl IriSlug {
    pub(crate) fn new(iri: &str) -> Self {
        let body = iri
            .strip_prefix("https://")
            .or_else(|| iri.strip_prefix("http://"))
            .unwrap_or(iri);
        let body = body
            .strip_suffix('/')
            .or_else(|| body.strip_suffix('#'))
            .unwrap_or(body);
        let mut slug = String::new();
        for byte in body.bytes() {
            if byte == b'/' {
                slug.push('_');
            } else if byte.is_ascii_alphanumeric() ||
                matches!(byte, b'-' | b'.')
            {
                slug.push(char::from(byte));
            } else {
                slug.push_str(&format!("~{byte:02x}"));
            }
        }
        if slug.is_empty() || slug.bytes().all(|byte| byte == b'.') {
            // `.`, `..` and the empty slug are not route segments.
            slug.insert(0, '~');
        }
        Self(slug)
    }

    /// The slug, a single route segment.
    pub(crate) fn as_str(&self) -> &str { &self.0 }
}

/// The route segments that mirror a source-relative file path, extension
/// included: `ontology/a-b.ttl` becomes `ontology/a-b.ttl/`.
pub(crate) struct SourcePath(String);

impl SourcePath {
    pub(crate) fn new(path: &str) -> Result<Self> {
        let mut route = String::new();
        for part in path.split('/') {
            ensure!(
                !part.is_empty() && part != "." && part != "..",
                "source path {path} has an empty or relative segment"
            );
            segment(part, &mut route);
            route.push('/');
        }
        Ok(Self(route))
    }

    /// The segments, ending in `/`.
    pub(crate) fn as_str(&self) -> &str { &self.0 }
}

/// The namespace of a term: its IRI up to the last `#` or `/`, or up to the
/// last `:` of an IRI with neither.
fn split(iri: &str) -> (&str, &str) {
    let cut = iri
        .rfind('#')
        .or_else(|| iri.rfind('/'))
        .or_else(|| iri.rfind(':'))
        .map_or(0, |index| index + 1);
    iri.split_at(cut)
}

/// The namespace IRI of a term, such as `https://example.org/core/` for
/// `https://example.org/core/Berth`.
pub(crate) fn namespace(iri: &str) -> &str { split(iri).0 }

/// The anchor of a term on its page, `term:<local name>`: the local name
/// with bytes outside `[A-Za-z0-9_-]` escaped as `.hh`. The `term:` prefix
/// keeps it apart from heading anchors, which never contain a colon.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TermAnchor(String);

impl TermAnchor {
    /// The anchor of a term that no other term on its page shares a local
    /// name with.
    pub(crate) fn plain(iri: &str) -> Self {
        let local = split(iri).1;
        let mut anchor = String::from("term:");
        for byte in local.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') {
                anchor.push(char::from(byte));
            } else {
                anchor.push_str(&format!(".{byte:02x}"));
            }
        }
        Self(anchor)
    }

    /// The plain anchor followed by `-` and the first `bytes` bytes of the
    /// SHA-256 of the IRI, in hexadecimal.
    fn qualified(iri: &str, bytes: usize) -> Self {
        let digest = Sha256::digest(iri.as_bytes());
        Self(format!(
            "{}-{}",
            Self::plain(iri).0,
            hex::encode(&digest[..bytes])
        ))
    }

    /// The anchor label, without `#`.
    pub(crate) fn as_str(&self) -> &str { &self.0 }
}

/// The term anchors of one page. Terms sharing a local name keep the plain
/// anchor for the one in the page's own namespace, or else the one first in
/// IRI order; the others take the qualified anchor.
#[derive(Debug, Default)]
pub(crate) struct TermAnchors(BTreeMap<NamedNode, TermAnchor>);

impl TermAnchors {
    /// Anchor `terms` on a page named by `naming`, if any.
    pub(crate) fn new<'a>(
        naming: Option<&NamedNode>,
        terms: impl IntoIterator<Item = &'a NamedNode>,
    ) -> Self {
        let home = naming.map(|naming| IriSlug::new(naming.as_str()));
        // bounded: the page's own terms.
        let mut by_anchor: BTreeMap<TermAnchor, BTreeSet<&NamedNode>> =
            BTreeMap::new();
        for term in terms {
            by_anchor
                .entry(TermAnchor::plain(term.as_str()))
                .or_default()
                .insert(term);
        }
        let mut anchors = BTreeMap::new();
        // bounded: the page's own terms.
        let mut taken: BTreeSet<TermAnchor> =
            by_anchor.keys().cloned().collect();
        for (plain, terms) in by_anchor {
            let owner = terms
                .iter()
                .find(|term| {
                    home.as_ref().is_some_and(|home| {
                        IriSlug::new(namespace(term.as_str())) == *home
                    })
                })
                .or_else(|| terms.first())
                .copied()
                .expect("an anchor has a term");
            for term in terms {
                let anchor = if term == owner {
                    plain.clone()
                } else {
                    // A local name may spell another term's eight-byte
                    // qualification; the whole digest then decides.
                    let short = TermAnchor::qualified(term.as_str(), 8);
                    let qualified = if taken.insert(short.clone()) {
                        short
                    } else {
                        TermAnchor::qualified(term.as_str(), 32)
                    };
                    taken.insert(qualified.clone());
                    qualified
                };
                anchors.insert(term.clone(), anchor);
            }
        }
        Self(anchors)
    }

    /// The anchor of a term of the page.
    pub(crate) fn get(&self, term: &NamedNode) -> Option<&TermAnchor> {
        self.0.get(term)
    }
}

#[cfg(test)]
mod tests;
