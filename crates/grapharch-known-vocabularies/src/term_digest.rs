//! Per-term digests of a vocabulary, so a modified copy can say which terms
//! it adds, removes or changes against the upstream version without shipping
//! the upstream content.
use {
    super::canonical::canonical_lines,
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedOrBlankNode, Term, Triple},
    sha2::{Digest, Sha256},
    std::collections::{BTreeMap, BTreeSet, HashMap},
};

/// Hex digits kept of each term's SHA-256: 64 bits tell terms apart.
const DIGEST_HEX: usize = 16;

/// The digest of each term of a vocabulary, by local name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TermDigests(BTreeMap<String, String>);

/// How a copy's terms differ from an upstream version.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TermDiff {
    pub(crate) added:   Vec<String>,
    pub(crate) removed: Vec<String>,
    pub(crate) changed: Vec<String>,
}

impl TermDigests {
    /// The digests of the terms in `namespaces` that `triples` describe:
    /// each term's own statements with the blank nodes they reach.
    pub(crate) fn of_triples(
        triples: &[Triple],
        namespaces: &[String],
    ) -> Self {
        // bounded: the statements of one known vocabulary copy.
        let mut by_subject: HashMap<&NamedOrBlankNode, Vec<&Triple>> =
            HashMap::new();
        for triple in triples {
            by_subject.entry(&triple.subject).or_default().push(triple);
        }
        let mut digests = BTreeMap::new();
        for subject in by_subject.keys() {
            let NamedOrBlankNode::NamedNode(iri) = subject else {
                continue
            };
            let Some(local) = local_name(iri.as_str(), namespaces) else {
                continue;
            };
            let closure = closure(subject, &by_subject);
            let lines = canonical_lines(closure);
            let digest = hex::encode(Sha256::digest(lines.as_bytes()));
            digests.insert(local.to_owned(), digest[..DIGEST_HEX].to_owned());
        }
        Self(digests)
    }

    /// Read the recorded `<local>=<hex>` list.
    pub(crate) fn parse(value: &str) -> Result<Self> {
        let mut digests = BTreeMap::new();
        for entry in value.split_whitespace() {
            let Some((local, digest)) = entry.rsplit_once('=') else {
                bail!("term digest {entry:?} must be <local name>=<hex>")
            };
            ensure!(
                digest.len() == DIGEST_HEX &&
                    digest.bytes().all(|b| b.is_ascii_hexdigit()),
                "term digest {entry:?} must end in {DIGEST_HEX} hex digits"
            );
            ensure!(
                digests
                    .insert(local.to_owned(), digest.to_owned())
                    .is_none(),
                "term {local} has two digests"
            );
        }
        Ok(Self(digests))
    }

    /// The recorded form: space-separated `<local>=<hex>`, in name order.
    #[cfg(any(test, feature = "refresh"))]
    pub(crate) fn render(&self) -> String {
        self.0
            .iter()
            .map(|(local, digest)| format!("{local}={digest}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub(crate) fn is_empty(&self) -> bool { self.0.is_empty() }

    /// How `self`, a copy, differs from `upstream`.
    pub(crate) fn diff(&self, upstream: &Self) -> TermDiff {
        let mut diff = TermDiff::default();
        let names: BTreeSet<&String> =
            self.0.keys().chain(upstream.0.keys()).collect();
        for name in names {
            match (self.0.get(name), upstream.0.get(name)) {
                (Some(_), None) => diff.added.push(name.clone()),
                (None, Some(_)) => diff.removed.push(name.clone()),
                (Some(ours), Some(theirs)) if ours != theirs => {
                    diff.changed.push(name.clone())
                },
                _ => {},
            }
        }
        diff
    }
}

impl TermDiff {
    /// One sentence summarising the counts, such as "adds 1 term, changes 2".
    pub(crate) fn summary(&self) -> String {
        let parts: Vec<String> = [
            ("adds", self.added.len()),
            ("removes", self.removed.len()),
            ("changes", self.changed.len()),
        ]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(verb, n)| {
            format!("{verb} {n} term{}", if n == 1 { "" } else { "s" })
        })
        .collect();
        if parts.is_empty() {
            "has the same terms with different other statements".to_owned()
        } else {
            parts.join(", ")
        }
    }
}

/// The local name of `iri` in the first namespace it is in.
pub(super) fn local_name<'a>(
    iri: &'a str,
    namespaces: &[String],
) -> Option<&'a str> {
    namespaces
        .iter()
        .find_map(|namespace| iri.strip_prefix(namespace.as_str()))
        .filter(|local| !local.is_empty())
}

/// The statements of `subject` and of the blank nodes they reach.
fn closure<'a>(
    subject: &'a NamedOrBlankNode,
    by_subject: &HashMap<&'a NamedOrBlankNode, Vec<&'a Triple>>,
) -> Vec<&'a Triple> {
    let mut out = Vec::new(); // bounded: within the vocabulary's statements.
    let mut seen = BTreeSet::new();
    let mut pending = vec![subject];
    while let Some(node) = pending.pop() {
        for triple in by_subject.get(node).into_iter().flatten() {
            out.push(*triple);
            if let Term::BlankNode(blank) = &triple.object &&
                seen.insert(blank.as_str()) &&
                let Some((key, _)) = by_subject.get_key_value(
                    &NamedOrBlankNode::BlankNode(blank.clone()),
                )
            {
                pending.push(key);
            }
        }
    }
    out
}
