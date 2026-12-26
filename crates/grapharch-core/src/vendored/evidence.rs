//! The content of a repository's copy of a known vocabulary: its canonical
//! hash, term digests and declared version.
use {
    super::{
        canonical::CanonicalHash,
        registry::KnownVocabulary,
        term_digest::TermDigests,
    },
    anyhow::{Context, Result, bail, ensure},
    grapharch_rdf_io::rdf::{Head, RdfDocument, RdfSyntax, SourceSyntax},
    oxrdf::{Literal, NamedNode, Term, Triple},
    std::path::Path,
};

/// The largest copy GraphArch reads to compare with a known vocabulary:
/// larger than any registered vocabulary, so a bigger file is not a copy.
const MAX_COPY_BYTES: u64 = 32 * 1024 * 1024;
const OWL_VERSION_IRI: &str = "http://www.w3.org/2002/07/owl#versionIRI";

/// What a copy contains.
#[derive(Clone, Debug)]
pub struct OntologyEvidence {
    pub hash:               CanonicalHash,
    pub(crate) terms:       TermDigests,
    /// The `owl:versionIRI` the copy declares for the ontology.
    pub(crate) version_iri: Option<NamedNode>,
}

impl OntologyEvidence {
    /// Read the files of one ontology as one copy of `vocabulary`.
    pub async fn read(
        files: &[&Path],
        ontology: &NamedNode,
        vocabulary: &KnownVocabulary,
    ) -> Result<Self> {
        let mut total = 0;
        // bounded: MAX_COPY_BYTES of RDF across the ontology's files.
        let mut triples = Vec::new();
        for (index, file) in files.iter().enumerate() {
            total += async_fs_io::metadata(file).await?.len();
            ensure!(
                total <= MAX_COPY_BYTES,
                "{} exceeds {MAX_COPY_BYTES} bytes, too large to compare with \
                 {}",
                file.display(),
                vocabulary.label
            );
            let bytes =
                async_fs_io::read_bounded(file, MAX_COPY_BYTES as usize)
                    .await?;
            // Each file has its own base, so that the files' blank nodes
            // stay apart, and no path of this machine enters the evidence.
            let base = format!("urn:grapharch:vocabulary-copy:{index}");
            triples.extend(Self::parse(file, &bytes, &base).await?);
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
        // The hash compares content, not checkout line endings: Git's
        // core.autocrlf turns the line breaks of a multi-line literal into
        // CRLF on Windows. Only the comparison normalises; the published
        // content keeps its bytes.
        let compared = Self::line_feed_literals(triples);
        Self {
            hash: CanonicalHash::of_triples(&compared),
            terms: TermDigests::of_triples(&compared, &vocabulary.namespaces),
            version_iri,
        }
    }

    /// `triples` with every CRLF inside a literal as LF.
    fn line_feed_literals(triples: &[Triple]) -> Vec<Triple> {
        // bounded: a copy of the caller's bounded statements.
        triples
            .iter()
            .map(|triple| {
                match &triple.object {
                    Term::Literal(literal)
                        if literal.value().contains("\r\n") =>
                    {
                        let value = literal.value().replace("\r\n", "\n");
                        let object = match literal.language() {
                            Some(language) => {
                                Literal::new_language_tagged_literal_unchecked(
                                    value, language,
                                )
                            },
                            None => {
                                Literal::new_typed_literal(
                                    value,
                                    literal.datatype().into_owned(),
                                )
                            },
                        };
                        Triple::new(
                            triple.subject.clone(),
                            triple.predicate.clone(),
                            object,
                        )
                    },
                    _ => triple.clone(),
                }
            })
            .collect()
    }

    /// The statements of one RDF file, in the syntax its name and content
    /// give.
    async fn parse(
        file: &Path,
        bytes: &[u8],
        base: &str,
    ) -> Result<Vec<Triple>> {
        let Some(SourceSyntax::Rdf(syntax)) =
            SourceSyntax::detect(file, &Head::from_bytes(bytes))
        else {
            bail!("{} is not an RDF file", file.display())
        };
        Self::parse_as(syntax, bytes, base)
            .await
            .with_context(|| format!("reading {}", file.display()))
    }

    /// The statements of `bytes` in `syntax`, from any graph.
    pub(crate) async fn parse_as(
        syntax: RdfSyntax,
        bytes: &[u8],
        base: &str,
    ) -> Result<Vec<Triple>> {
        let mut reader = RdfDocument::new(bytes, syntax, base).reader()?;
        let mut triples = Vec::new(); // bounded: by the caller's byte limit.
        while let Some(quad) = reader.next_quad().await? {
            triples.push(Triple::from(quad));
        }
        Ok(triples)
    }
}
