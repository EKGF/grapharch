//! The stable route scheme of Data pages and term anchors, documented in
//! `docs/usage/chapters.md#stable-routes`.
//!
//! - A page named by an IRI, an ontology or a SKOS concept scheme, is routed by
//!   its readable slug, `OntologySlug`.
//! - Any other file page mirrors the file's path: `SourcePath`.
//! - A term is anchored on its page by its IRI's local name: `TermAnchor`.
//!
//! Every encoding is injective, escaping other bytes as `~hh`, so two
//! distinct inputs never share a route.
use {
    crate::pdf_name::Slug,
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::collections::{BTreeMap, BTreeSet},
};

/// The Data section that routes ontology pages.
pub const ONTOLOGIES: &str = "data/ontologies/";
/// The Data section that routes concept scheme pages.
pub const TAXONOMIES: &str = "data/taxonomies/";
/// The directory of every specification edition and of the Specs landing
/// page: `spec/<slug>/`, or `spec/<slug>/<version>/` for one of several
/// versions.
pub const SPECIFICATIONS: &str = "spec/";
/// The Specs landing page when one of the versions has the address
/// [`SPECIFICATIONS`].
pub const SPECIFICATION_VERSIONS: &str = "spec-versions/";
/// The directory of every specification's PDF edition.
pub(crate) const PDFS: &str = "pdf/";

/// The site route of a specification's PDF edition: `pdf/<slug>.pdf`, or
/// `pdf/<slug>-<version>.pdf` for one of several versions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfRoute(String);

impl PdfRoute {
    pub fn new(slug: &str, version: Option<&str>) -> Self {
        Self(match version {
            Some(version) => format!("{PDFS}{slug}-{version}.pdf"),
            None => format!("{PDFS}{slug}.pdf"),
        })
    }

    /// The route, relative to the site root.
    pub fn as_str(&self) -> &str { &self.0 }

    /// The link to the PDF from a page `up` levels below the site root,
    /// written as `../` repeated.
    pub fn href(&self, up: &str) -> String { format!("{up}{}", self.0) }
}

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

/// The directory of the routes that resolve an ontology or concept scheme
/// IRI to its page, for links from other websites.
pub(crate) const IRI_RESOLVER: &str = "iri/";

/// The IRI of an ontology or concept scheme as one route segment beneath
/// [`IRI_RESOLVER`], which redirects to its page: an `http` or `https`
/// scheme and one trailing `/` or `#` dropped (so `…/core#`, `…/core/` and
/// `…/core` share it), each `/` as `_` and every other byte outside
/// `[A-Za-z0-9.-]`, `_` included, as `~hh`. Another website can compute it
/// from the IRI alone. `https://example.org/a/b#` becomes `example.org_a_b`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct IriSlug(String);

impl IriSlug {
    pub fn new(iri: &str) -> Self {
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

    /// The resolver route of the IRI, such as `iri/example.org_a_b/`.
    pub fn route(&self) -> String { format!("{IRI_RESOLVER}{}/", self.0) }
}

/// Path segments that name no particular ontology.
const GENERIC_SEGMENTS: [&str; 14] = [
    "ontology",
    "ontologies",
    "onto",
    "spec",
    "specs",
    "specification",
    "ns",
    "def",
    "vocab",
    "vocabulary",
    "vocabularies",
    "schema",
    "schemas",
    "resource",
];
/// Most bytes of a slug, as for PDF file names.
const MAX_SLUG: usize = 64;

/// The human-readable slug of an ontology or concept scheme, shared by its
/// Data page, specification and PDF: lowercase ASCII words joined by
/// hyphens, a valid [`Slug`]. It is an overlay's `ga:slug`, else the
/// ontology's preferred namespace prefix, else [`Self::readable`] from the
/// IRI path. Slugs that collide are told apart by [`Self::qualified`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OntologySlug(Slug);

impl OntologySlug {
    pub fn new(slug: Slug) -> Self { Self(slug) }

    /// The IRI path without its host, generic segments (`ontology`, `spec`,
    /// …), numeric and version segments and a repeated last segment, each
    /// camel-case word split, lowercased and joined by hyphens; the last
    /// words are kept when that exceeds 64 bytes. FIBO's
    /// `…/fibo/ontology/FND/Relations/Relations/` reads `fibo-fnd-relations`.
    /// `None` when no word remains.
    pub fn readable(iri: &str) -> Option<Self> {
        let body = iri.split_once("://").map_or(iri, |(_, rest)| rest);
        let path = if iri.contains("://") {
            body.split_once('/').map_or("", |(_, path)| path)
        } else {
            // `urn:example:notes`: every part after the scheme.
            body.split_once(':').map_or("", |(_, rest)| rest)
        };
        let mut segments: Vec<String> = Vec::new();
        for segment in path.split(['/', '#', ':']) {
            let segment = [".owl", ".ttl", ".rdf"]
                .iter()
                .find_map(|extension| {
                    segment
                        .len()
                        .checked_sub(extension.len())
                        .filter(|&at| {
                            segment.is_char_boundary(at) &&
                                segment[at..].eq_ignore_ascii_case(extension)
                        })
                        .map(|at| &segment[..at])
                })
                .unwrap_or(segment);
            let lower = segment.to_ascii_lowercase();
            let words = Self::words(segment).join("-");
            if words.is_empty() ||
                GENERIC_SEGMENTS.contains(&lower.as_str()) ||
                Self::versionish(&lower) ||
                segments.last() == Some(&words)
            {
                continue;
            }
            segments.push(words);
        }
        let words: Vec<&str> = segments
            .iter()
            .flat_map(|segment| segment.split('-'))
            .filter(|word| !word.is_empty())
            .collect();
        let mut kept: Vec<&str> = Vec::new();
        let mut length = 0;
        for word in words.iter().rev() {
            let extra = word.len() + usize::from(!kept.is_empty());
            if length + extra > MAX_SLUG {
                break;
            }
            length += extra;
            kept.push(word);
        }
        kept.reverse();
        Slug::try_new(&kept.join("-")).ok().map(Self)
    }

    /// A segment of digits, dots and hyphens, or `v` and a number, such as
    /// a date or a version.
    fn versionish(segment: &str) -> bool {
        let digits = segment.strip_prefix('v').unwrap_or(segment);
        !digits.is_empty() &&
            digits.bytes().all(|byte| {
                byte.is_ascii_digit() || matches!(byte, b'.' | b'-')
            })
    }

    /// The lowercase ASCII words of a segment, camel case split:
    /// `LegalEntities` reads `legal`, `entities`.
    fn words(segment: &str) -> Vec<String> {
        let mut words = Vec::new();
        let mut word = String::new();
        let mut previous: Option<char> = None;
        for character in segment.chars() {
            if !character.is_ascii_alphanumeric() {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                previous = None;
                continue;
            }
            if character.is_ascii_uppercase() &&
                previous.is_some_and(|before| before.is_ascii_lowercase())
            {
                words.push(std::mem::take(&mut word));
            }
            word.push(character.to_ascii_lowercase());
            previous = Some(character);
        }
        if !word.is_empty() {
            words.push(word);
        }
        words
    }

    /// The slug followed by `-` and six hex digits of the SHA-256 of the
    /// IRI, telling apart ontologies whose slugs collide.
    pub fn qualified(&self, iri: &str) -> Option<Self> {
        let digest = hex::encode(&Sha256::digest(iri.as_bytes())[..3]);
        let base = self.0.as_str();
        let keep = base.len().min(MAX_SLUG - 7);
        let base = base[..keep].trim_end_matches('-');
        Slug::try_new(&format!("{base}-{digest}")).ok().map(Self)
    }

    pub fn as_str(&self) -> &str { self.0.as_str() }

    /// The slug as a file-name slug.
    pub fn slug(&self) -> &Slug { &self.0 }
}

/// The route segments that mirror a source-relative file path, extension
/// included: `ontology/a-b.ttl` becomes `ontology/a-b.ttl/`.
pub struct SourcePath(String);

impl SourcePath {
    pub fn new(path: &str) -> Result<Self> {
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
    pub fn as_str(&self) -> &str { &self.0 }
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
pub struct TermAnchor(String);

impl TermAnchor {
    /// The anchor of a term that no other term on its page shares a local
    /// name with.
    pub(crate) fn plain(iri: &str) -> Self {
        let local = split(iri).1;
        let mut anchor = String::from("term:");
        Self::escape(local, &mut anchor);
        Self(anchor)
    }

    /// Append `value`, with bytes outside `[A-Za-z0-9_-]` as `.hh`.
    fn escape(value: &str, anchor: &mut String) {
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') {
                anchor.push(char::from(byte));
            } else {
                anchor.push_str(&format!(".{byte:02x}"));
            }
        }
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
    pub fn as_str(&self) -> &str { &self.0 }
}

/// The anchor of a term in a specification, `<prefix>-<local name>`, such as
/// `ekg-artgov-Authority`, with the bytes of both that are escaped in a
/// [`TermAnchor`] escaped here too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedTermAnchor(String);

impl NamedTermAnchor {
    /// Most bytes of an anchor.
    const MAX: usize = 512;

    /// The anchor of the compact IRI `prefix:local`. `None` when one of the
    /// two is empty, or the anchor would be too long.
    pub fn new(prefix: &str, local: &str) -> Option<Self> {
        if prefix.is_empty() || local.is_empty() {
            return None;
        }
        let mut anchor = String::new();
        TermAnchor::escape(prefix, &mut anchor);
        anchor.push('-');
        TermAnchor::escape(local, &mut anchor);
        // The hash of a qualified anchor must fit as well.
        (anchor.len() + 17 <= Self::MAX).then_some(Self(anchor))
    }

    /// `name` for one of several terms that have it: followed by `-` and the
    /// first 16 hex digits of the SHA-256 of the term's IRI.
    pub fn qualified(name: &str, iri: &str) -> String {
        let digest = Sha256::digest(iri.as_bytes());
        format!("{name}-{}", hex::encode(&digest[..8]))
    }

    /// The anchor, without `#`.
    pub fn as_str(&self) -> &str { &self.0 }
}

/// The term anchors of one page. Terms sharing a local name keep the plain
/// anchor for the one in the page's own namespace, or else the one first in
/// IRI order; the others take the qualified anchor.
#[derive(Debug, Default)]
pub struct TermAnchors(BTreeMap<NamedNode, TermAnchor>);

impl TermAnchors {
    /// Anchor `terms` on a page named by `naming`, if any.
    pub fn new<'a>(
        naming: Option<&NamedNode>,
        terms: impl IntoIterator<Item = &'a NamedNode>,
    ) -> Self {
        let home = naming.map(NamedNode::as_str);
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
                    home.is_some_and(|home| {
                        Self::same_namespace(namespace(term.as_str()), home)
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

    /// Whether a namespace is the naming IRI, ignoring one trailing `/` or
    /// `#`.
    fn same_namespace(namespace: &str, naming: &str) -> bool {
        let trim = |iri: &str| {
            iri.strip_suffix('/')
                .or_else(|| iri.strip_suffix('#'))
                .unwrap_or(iri)
                .to_owned()
        };
        trim(namespace) == trim(naming)
    }

    /// The anchor of a term of the page.
    pub fn get(&self, term: &NamedNode) -> Option<&TermAnchor> {
        self.0.get(term)
    }
}

#[cfg(test)]
mod tests;
