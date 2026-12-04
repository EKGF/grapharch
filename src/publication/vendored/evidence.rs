//! The content of a repository's copy of a known vocabulary: its canonical
//! hash, term digests and declared version.
use {
    super::{
        canonical::CanonicalHash,
        registry::KnownVocabulary,
        term_digest::TermDigests,
    },
    anyhow::{Context, Result, ensure},
    oxrdf::{NamedNode, Term, Triple},
    oxrdfio::{RdfFormat, RdfParser},
    std::path::Path,
};

/// The largest copy GraphArch reads to compare with a known vocabulary:
/// larger than any registered vocabulary, so a bigger file is not a copy.
const MAX_COPY_BYTES: u64 = 32 * 1024 * 1024;
const OWL_VERSION_IRI: &str = "http://www.w3.org/2002/07/owl#versionIRI";

/// What a copy contains.
#[derive(Clone, Debug)]
pub(crate) struct OntologyEvidence {
    pub(crate) hash:        CanonicalHash,
    pub(crate) terms:       TermDigests,
    /// The `owl:versionIRI` the copy declares for the ontology.
    pub(crate) version_iri: Option<NamedNode>,
}

impl OntologyEvidence {
    /// Read the files of one ontology as one copy of `vocabulary`.
    pub(crate) async fn read(
        files: &[&Path],
        ontology: &NamedNode,
        vocabulary: &KnownVocabulary,
    ) -> Result<Self> {
        let mut total = 0;
        // bounded: MAX_COPY_BYTES of RDF across the ontology's files.
        let mut triples = Vec::new();
        for file in files {
            total += tokio::fs::metadata(file).await?.len();
            ensure!(
                total <= MAX_COPY_BYTES,
                "{} exceeds {MAX_COPY_BYTES} bytes, too large to compare with \
                 {}",
                file.display(),
                vocabulary.label
            );
            let bytes = tokio::fs::read(file).await?;
            triples.extend(Self::parse(file, &bytes)?);
        }
        Ok(Self::of_triples(&triples, ontology, vocabulary))
    }

    /// The evidence of parsed statements.
    pub(crate) fn of_triples(
        triples: &[Triple],
        ontology: &NamedNode,
        vocabulary: &KnownVocabulary,
    ) -> Self {
        let version_iri = triples.iter().find_map(|triple| {
            match (&triple.subject, &triple.object) {
                (
                    oxrdf::NamedOrBlankNode::NamedNode(subject),
                    Term::NamedNode(version),
                ) if subject == ontology &&
                    triple.predicate.as_str() == OWL_VERSION_IRI =>
                {
                    Some(version.clone())
                },
                _ => None,
            }
        });
        Self {
            hash: CanonicalHash::of_triples(triples),
            terms: TermDigests::of_triples(triples, &vocabulary.namespaces),
            version_iri,
        }
    }

    /// The statements of one RDF file, in the format its name gives.
    pub(crate) fn parse(file: &Path, bytes: &[u8]) -> Result<Vec<Triple>> {
        let format = file
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(RdfFormat::from_extension)
            .with_context(|| {
                format!("{} has no RDF file extension", file.display())
            })?;
        Self::parse_as(format, bytes)
            .with_context(|| format!("reading {}", file.display()))
    }

    /// The statements of `bytes` in `format`, from any graph.
    pub(crate) fn parse_as(
        format: RdfFormat,
        bytes: &[u8],
    ) -> Result<Vec<Triple>> {
        let mut triples = Vec::new(); // bounded: by the caller's byte limit.
        for quad in RdfParser::from_format(format).for_slice(bytes) {
            triples.push(Triple::from(quad?));
        }
        Ok(triples)
    }
}
