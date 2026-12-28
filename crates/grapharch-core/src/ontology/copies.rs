//! Copies of GraphArch's own ontology files in a repository. A discovery
//! passes over them, in any format and of any version, as if they did not
//! exist: the files in the program decide what a GraphArch term means.
use {
    super::{BuiltIn, IRI},
    crate::{namespace::NAMESPACE, source_file::SourceFile},
    anyhow::{Context, Result},
    grapharch_rdf_io::{
        MAX_RDF_BYTES,
        owl::{DeclaredProperties, Mapped, OwlReadBounds, OwlReader, OwlToRdf},
        rdf::{
            Head,
            OwlSyntax,
            QuadReader,
            RdfSyntax,
            ReadBounds,
            SourceSyntax,
            TermBridge,
        },
    },
    oxrdf::{GraphName, NamedOrBlankNode, Quad, Term},
    std::{collections::HashSet, num::NonZeroUsize, path::Path},
};

/// The bytes every copy contains, in whatever format: the host of the
/// ontology's IRI. Most files are told apart by them alone.
const MARK: &[u8] = b"ekgf.org/";
const IS_DEFINED_BY: &str = "http://www.w3.org/2000/01/rdf-schema#isDefinedBy";

/// Whether the file at `path` is a copy of one of GraphArch's own ontology
/// files.
///
/// It is one when it declares one of GraphArch's ontologies. A copy from
/// before each file did so is one when it describes nothing but what
/// GraphArch's own files describe.
pub async fn is_copy(path: &Path) -> Result<bool> {
    if !may_hold_statements(path) {
        return Ok(false);
    }
    // A file that is gone, or cannot be read, is for its collector to report.
    match async_fs_io::metadata(path).await {
        Ok(file) if file.is_file() && file.len() <= MAX_RDF_BYTES => {},
        _ => return Ok(false),
    }
    let bytes = async_fs_io::read_bounded(path, MAX_RDF_BYTES as usize)
        .await
        .with_context(|| format!("read {}", path.display()))?;
    if !bytes.windows(MARK.len()).any(|window| window == MARK) {
        return Ok(false);
    }
    let base = SourceFile::from(path.to_owned()).base()?;
    let comparison = Comparison::with(BuiltIn::shipped().await?);
    match SourceSyntax::detect(path, &Head::from_bytes(&bytes)) {
        Some(SourceSyntax::Rdf(syntax)) => {
            comparison.of_rdf(&bytes, syntax, base.as_str()).await
        },
        Some(SourceSyntax::Owl(syntax)) => {
            comparison.of_owl(&bytes, syntax, base.as_str()).await
        },
        None => Ok(false),
    }
}

/// Whether the extension is one of an RDF or OWL document. A web page is
/// not an ontology file, even when it holds statements.
fn may_hold_statements(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("xml") ||
                extension.eq_ignore_ascii_case("json") ||
                OwlSyntax::discovered(path) ||
                RdfSyntax::from_extension(extension).is_some_and(|syntax| {
                    !matches!(
                        syntax,
                        RdfSyntax::HtmlRdfa | RdfSyntax::XhtmlRdfa
                    )
                })
        })
}

/// What a document describes, compared with the files in the program.
struct Comparison<'a> {
    built_in: &'a BuiltIn,
    /// Whether the document describes something that is GraphArch's own.
    own:      bool,
    /// Whether it describes something that is not in GraphArch's files.
    foreign:  bool,
    /// GraphArch terms that this release does not define, as an older copy
    /// has, until the document says that GraphArch defines them.
    // bounded: the names in one document of MAX_RDF_BYTES, as is `retired`.
    unknown: HashSet<String>,
    retired:  HashSet<String>,
}

impl<'a> Comparison<'a> {
    fn with(built_in: &'a BuiltIn) -> Self {
        Self {
            built_in,
            own: false,
            foreign: false,
            unknown: HashSet::new(),
            retired: HashSet::new(),
        }
    }

    /// A document that cannot be read to its end is a copy when the part
    /// that can be read declares it; it is then not reported as invalid.
    async fn of_rdf(
        mut self,
        bytes: &[u8],
        syntax: RdfSyntax,
        base: &str,
    ) -> Result<bool> {
        let mut reader = QuadReader::new(
            bytes,
            syntax,
            base,
            ReadBounds::for_document(document_bytes()?),
        )?;
        loop {
            match reader.next_quad().await {
                Ok(Some(quad)) => {
                    if self.settles(&quad) {
                        return Ok(true);
                    }
                },
                Ok(None) => return Ok(self.only_describes_built_ins()),
                Err(error) if error.is_document_error() => return Ok(false),
                Err(error) => return Err(error.into()),
            }
        }
    }

    async fn of_owl(
        mut self,
        bytes: &[u8],
        syntax: OwlSyntax,
        base: &str,
    ) -> Result<bool> {
        let bounds = OwlReadBounds::for_document(document_bytes()?);
        let declared =
            match DeclaredProperties::read(bytes, syntax, bounds).await {
                Ok(declared) => declared,
                // The part before the error can still declare a copy.
                Err(error) if error.is_document_error() => {
                    DeclaredProperties::default()
                },
                Err(error) => return Err(error.into()),
            };
        let mut reader = OwlReader::new(bytes, syntax, base, bounds, declared)?;
        let mut mapping = OwlToRdf::new(base);
        loop {
            let event = match reader.next_event().await {
                Ok(Some(event)) => event,
                Ok(None) => return Ok(self.only_describes_built_ins()),
                Err(error) if error.is_document_error() => return Ok(false),
                Err(error) => return Err(error.into()),
            };
            let Ok(Mapped::Triples(triples)) = mapping.event(&event).await
            else {
                continue;
            };
            for triple in &triples {
                if let Ok(quad) =
                    TermBridge::quad_of_triple(triple, GraphName::DefaultGraph) &&
                    self.settles(&quad)
                {
                    return Ok(true);
                }
            }
        }
    }

    /// Take in one statement. True when it settles that this is a copy.
    fn settles(&mut self, quad: &Quad) -> bool {
        if self.built_in.declared_by(quad) {
            return true;
        }
        if self.foreign {
            return false;
        }
        let NamedOrBlankNode::NamedNode(subject) = &quad.subject else {
            return false;
        };
        let subject = subject.as_str();
        if self.built_in.describes(subject) {
            self.own |= self.built_in.owns(subject);
        } else if !subject.starts_with(NAMESPACE) {
            self.foreign = true;
        } else if quad.predicate.as_str() == IS_DEFINED_BY &&
            matches!(&quad.object, Term::NamedNode(ontology)
                if ontology.as_str() == IRI ||
                    self.built_in.defines(ontology.as_str()))
        {
            self.retired.insert(subject.to_owned());
        } else if !self.unknown.contains(subject) {
            self.unknown.insert(subject.to_owned());
        }
        false
    }

    fn only_describes_built_ins(&self) -> bool {
        self.own && !self.foreign && self.unknown.is_subset(&self.retired)
    }
}

fn document_bytes() -> Result<NonZeroUsize> {
    NonZeroUsize::new(MAX_RDF_BYTES as usize)
        .context("the RDF byte limit is positive")
}

#[cfg(test)]
mod tests;
