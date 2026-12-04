//! The canonical content hash of RDF statements: SHA-256 over their RDFC-1.0
//! canonical N-Triples, one sorted line per statement, so neither the
//! serialization format, prefixes, statement order nor blank node labels
//! change it.
use {
    anyhow::{Result, ensure},
    oxrdf::{
        Dataset,
        GraphName,
        QuadRef,
        Triple,
        dataset::{CanonicalizationAlgorithm, CanonicalizationHashAlgorithm},
    },
    sha2::{Digest, Sha256},
    std::fmt,
};

const SCHEME: &str = "sha256:";

/// A `sha256:<64 lowercase hex>` hash of canonical RDF.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CanonicalHash(String);

impl CanonicalHash {
    /// Validate a recorded hash.
    pub(crate) fn try_new(value: &str) -> Result<Self> {
        let hex = value.strip_prefix(SCHEME).unwrap_or_default();
        ensure!(
            hex.len() == 64 &&
                hex.bytes().all(|b| {
                    b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
                }),
            "canonical hash {value:?} must be sha256:<64 lowercase hex digits>"
        );
        Ok(Self(value.to_owned()))
    }

    /// The hash of `triples`. The caller bounds them: only a copy of a
    /// known vocabulary, itself bounded by the registry, is hashed.
    pub(crate) fn of_triples<'a>(
        triples: impl IntoIterator<Item = &'a Triple>,
    ) -> Self {
        let digest = Sha256::digest(canonical_lines(triples).as_bytes());
        Self(format!("{SCHEME}{}", hex::encode(digest)))
    }

    pub(crate) fn as_str(&self) -> &str { &self.0 }
}

impl fmt::Display for CanonicalHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The RDFC-1.0 canonical N-Triples document of `triples`.
pub(super) fn canonical_lines<'a>(
    triples: impl IntoIterator<Item = &'a Triple>,
) -> String {
    let mut dataset = Dataset::new();
    for triple in triples {
        dataset.insert(QuadRef::new(
            &triple.subject,
            &triple.predicate,
            &triple.object,
            GraphName::DefaultGraph.as_ref(),
        ));
    }
    dataset.canonicalize(CanonicalizationAlgorithm::Rdfc10 {
        hash_algorithm: CanonicalizationHashAlgorithm::Sha256,
    });
    // bounded: one line per statement of the caller's bounded input.
    let mut lines: Vec<String> = dataset
        .iter()
        .map(|quad| {
            format!(
                "{} {} {} .\n",
                quad.subject, quad.predicate, quad.object
            )
        })
        .collect();
    lines.sort_unstable();
    lines.dedup();
    lines.concat()
}
