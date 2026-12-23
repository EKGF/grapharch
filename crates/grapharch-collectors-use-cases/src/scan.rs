//! What one RDF file says about use cases, read before it is collected.
use {
    crate::vocabulary::{self, MARKERS, OWL_ONTOLOGY},
    anyhow::{Context, Result},
    async_fs_io::AsyncFile as File,
    grapharch_collector_support::source::MAX_RDF_BYTES,
    grapharch_core::{
        namespace::RDF_TYPE,
        rdf_codec::{Head, QuadReader, RdfSyntax, ReadBounds, SourceSyntax},
    },
    oxrdf::{NamedNode, NamedOrBlankNode, Term},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::Path,
    },
    tokio::io::{AsyncReadExt, BufReader},
};

/// What kind of thing a companion document can belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum OwnerKind {
    UseCase,
    Story,
}

/// One use case or story a file defines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    pub(crate) iri:  NamedNode,
    pub(crate) kind: OwnerKind,
    pub(crate) slug: Option<String>,
}

/// One query file an implementation names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct QueryReference {
    /// The implementation, or `None` when it has no IRI to bind text to.
    pub(crate) implementation: Option<NamedNode>,
    pub(crate) file_name:      String,
}

/// The use case facts of one RDF file.
#[derive(Debug)]
pub(crate) struct FileScan {
    pub(crate) syntax:      RdfSyntax,
    /// Statements read, or `None` when the file has a syntax error or is too
    /// large to count without holding it.
    pub(crate) statements:  Option<u64>,
    pub(crate) ontology:    bool,
    pub(crate) stereotypes: bool,
    // bounded: the statements of one file of at most MAX_RDF_BYTES; a larger
    // file has none.
    pub(crate) owners:      Vec<Owner>,
    /// The datasets the file describes, which scenarios name.
    pub(crate) datasets:    BTreeSet<NamedNode>,
    pub(crate) queries:     BTreeSet<QueryReference>,
}

impl FileScan {
    /// Read `path`, or nothing when it is no RDF serialization.
    pub(crate) async fn read(path: &Path) -> Result<Option<Self>> {
        let head = Head::of_file(path).await?;
        let Some(SourceSyntax::Rdf(syntax)) = SourceSyntax::detect(path, &head)
        else {
            return Ok(None)
        };
        let base =
            url::Url::from_file_path(async_fs_io::canonicalize(path).await?)
                .map_err(|()| {
                    anyhow::anyhow!("invalid source URL: {}", path.display())
                })?;
        let bytes = async_fs_io::metadata(path).await?.len();
        let limit = std::num::NonZeroUsize::new(MAX_RDF_BYTES as usize)
            .context("the RDF byte limit is positive")?;
        let mut bounds = ReadBounds::for_document(limit);
        // The RDF collector reports a file above the limit and collects none
        // of its statements: here they are only counted, one at a time.
        let counted_only = bytes > MAX_RDF_BYTES;
        let mut scan = Self {
            syntax,
            statements: Some(0),
            ontology: false,
            stereotypes: false,
            owners: Vec::new(),
            datasets: BTreeSet::new(),
            queries: BTreeSet::new(),
        };
        if counted_only {
            if !Self::streams(syntax) {
                scan.statements = None;
                return Ok(Some(scan));
            }
            bounds.document_bytes =
                usize::try_from(bytes)?.max(1).try_into()?;
        }
        let mut reader = QuadReader::new(
            BufReader::new(File::open(path).await?),
            syntax,
            base.as_str(),
            bounds,
        )?;
        let mut owners = BTreeMap::new(); // bounded: see `owners`.
        let mut slugs: BTreeMap<NamedNode, String> = BTreeMap::new(); // bounded: see `owners`.
        loop {
            let quad = match reader.next_quad().await {
                Ok(Some(quad)) => quad,
                Ok(None) => break,
                // The RDF collector reports the error itself.
                Err(error) if error.is_document_error() => {
                    scan.statements = None;
                    break;
                },
                Err(error) => return Err(error.into()),
            };
            if let Some(count) = &mut scan.statements {
                *count += 1;
            }
            let predicate = quad.predicate.as_str();
            if counted_only {
                // An ontology is no use case file, whatever its size.
                scan.ontology |= predicate == RDF_TYPE &&
                    matches!(&quad.object, Term::NamedNode(class)
                        if class.as_str() == OWL_ONTOLOGY);
                continue;
            }
            match (&quad.subject, &quad.object) {
                (subject, Term::NamedNode(class)) if predicate == RDF_TYPE => {
                    let class = class.as_str();
                    scan.ontology |= class == OWL_ONTOLOGY;
                    scan.stereotypes |= vocabulary::is_stereotype(class);
                    if vocabulary::is_dataset(class) &&
                        let NamedOrBlankNode::NamedNode(iri) = subject
                    {
                        scan.datasets.insert(iri.clone());
                    }
                    let kind = if vocabulary::is_use_case(class) {
                        OwnerKind::UseCase
                    } else if vocabulary::is_story(class) {
                        OwnerKind::Story
                    } else {
                        continue;
                    };
                    if let NamedOrBlankNode::NamedNode(iri) = subject {
                        owners.insert(iri.clone(), kind);
                    }
                },
                (NamedOrBlankNode::NamedNode(iri), Term::Literal(value))
                    if vocabulary::is_slug(predicate) =>
                {
                    slugs
                        .entry(iri.clone())
                        .and_modify(|known| {
                            if value.value() < known.as_str() {
                                value.value().clone_into(known);
                            }
                        })
                        .or_insert_with(|| value.value().to_owned());
                },
                (subject, Term::Literal(value))
                    if vocabulary::is_file_name(predicate) =>
                {
                    scan.queries.insert(QueryReference {
                        implementation: match subject {
                            NamedOrBlankNode::NamedNode(iri) => {
                                Some(iri.clone())
                            },
                            NamedOrBlankNode::BlankNode(_) => None,
                        },
                        file_name:      value.value().to_owned(),
                    });
                },
                _ => {},
            }
        }
        scan.owners = owners
            .into_iter()
            .map(|(iri, kind)| {
                let slug = slugs.remove(&iri);
                Owner { iri, kind, slug }
            })
            .collect();
        Ok(Some(scan))
    }

    /// Whether statements of `syntax` are read without holding the document.
    fn streams(syntax: RdfSyntax) -> bool {
        !matches!(
            syntax,
            RdfSyntax::JsonLd | RdfSyntax::HtmlRdfa | RdfSyntax::XhtmlRdfa
        )
    }

    pub(crate) fn defines_use_case(&self) -> bool {
        self.owners
            .iter()
            .any(|owner| owner.kind == OwnerKind::UseCase)
    }
}

/// Whether `path` names an ontology of use cases or outcomes at all. A file
/// that does not cannot define a use case or a stereotype, so it is not
/// parsed twice.
pub(crate) async fn mentions_use_cases(path: &Path) -> Result<bool> {
    let longest = MARKERS.iter().map(|marker| marker.len()).max();
    let kept = longest.unwrap_or(1) - 1;
    let mut file = File::open(path).await?;
    let mut window = Vec::new(); // bounded: one chunk plus the marker.
    let mut chunk = vec![0_u8; 64 * 1024]; // bounded: one read chunk.
    loop {
        let read = file.read(&mut chunk).await?;
        if read == 0 {
            return Ok(false);
        }
        window.extend_from_slice(&chunk[..read]);
        if MARKERS.iter().any(|marker| {
            window.windows(marker.len()).any(|bytes| bytes == *marker)
        }) {
            return Ok(true);
        }
        let keep = window.len().min(kept);
        window.drain(..window.len() - keep);
    }
}
