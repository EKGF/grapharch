//! What an ontology specification requires of its source: a configured
//! `ga:ontologySource` declares its namespace and front matter explicitly; an
//! ontology a zero-configuration build discovers is published with what it
//! declares, and an absent annotation omits its section rather than failing.
use {
    super::structure,
    crate::publication::{
        core::view::RevisionView,
        documentors::support::{
            description,
            namespace_bindings::NamespaceBindings,
        },
    },
    anyhow::{Result, bail},
    oxrdf::{NamedNode, Term},
};

const PREFERRED_URI: &str = "http://purl.org/vocab/vann/preferredNamespaceUri";
const PREFERRED_PREFIX: &str =
    "http://purl.org/vocab/vann/preferredNamespacePrefix";

/// How strictly a specification reads its ontology source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourcePolicy<'a> {
    /// A configured `ga:ontologySource`: the VANN namespace and every
    /// front-matter annotation are required.
    Configured,
    /// An ontology discovered by a zero-configuration build: the VANN
    /// namespace is used when declared, absent front matter is omitted, and
    /// a term without one label and definition is shown with its
    /// annotation gaps instead of failing the build. The abstract is the
    /// ontology's `dct:description`, or else its `rdfs:comment`; `status` is
    /// the generator's own statement of what the document is.
    Discovered { status: &'a str },
}

impl SourcePolicy<'_> {
    /// The display bindings of the ontology's specification.
    pub(super) async fn bindings(
        self,
        source: &RevisionView,
        ontology: &NamedNode,
    ) -> Result<NamespaceBindings> {
        let mut values = Vec::new(); // bounded: two VANN properties.
        for property in [PREFERRED_URI, PREFERRED_PREFIX] {
            match source
                .optional_by(ontology, &NamedNode::new(property)?)
                .await?
            {
                Some(Term::Literal(value)) => {
                    values.push(value.value().to_owned());
                },
                Some(_) => {
                    bail!("preferred namespace declarations must be literals")
                },
                None if matches!(self, Self::Discovered { .. }) => {},
                None => bail!("ontology must declare {property}"),
            }
        }
        match values.as_slice() {
            [namespace, prefix] => structure::prefixes(namespace, prefix),
            [] => Ok(structure::default_prefixes()),
            _ => {
                bail!(
                    "ontology {ontology} declares only one of \
                     vann:preferredNamespaceUri and \
                     vann:preferredNamespacePrefix"
                )
            },
        }
    }

    /// The body of one front-matter section, or `None` to omit it.
    pub(super) async fn front_matter(
        self,
        source: &RevisionView,
        ontology: &NamedNode,
        kind: &str,
        property: &str,
    ) -> Result<Option<String>> {
        if property == RDFS_COMMENT &&
            let Some(body) =
                description::read(source, ontology, "en").await?
        {
            return Ok(Some(body));
        }
        match self {
            Self::Configured => {
                match source
                    .optional_by(ontology, &NamedNode::new(property)?)
                    .await?
                {
                    Some(Term::Literal(body)) => Ok(Some(body.value().into())),
                    Some(_) => bail!("ontology front matter requires literals"),
                    None => {
                        bail!(
                            "ontology missing front-matter annotation \
                             {property}"
                        )
                    },
                }
            },
            Self::Discovered { status } => {
                let descriptions =
                    english(source, ontology, DCT_DESCRIPTION).await?;
                Ok(match kind {
                    "abstract" if descriptions.is_empty() => {
                        // The W3C front matter needs an Abstract; an
                        // ontology that describes itself nowhere shows the
                        // gap there, as the document does for terms.
                        Some(
                            joined(
                                english(source, ontology, RDFS_COMMENT).await?,
                            )
                            .unwrap_or_else(|| {
                                tracing::warn!(
                                    code = "ontology-without-description",
                                    %ontology,
                                    "the ontology declares no English \
                                     dct:description or rdfs:comment"
                                );
                                format!(
                                    "*{ontology} declares no English \
                                     `dct:description` or `rdfs:comment`.*"
                                )
                            }),
                        )
                    },
                    "abstract" => joined(descriptions),
                    "status" => Some(status.to_owned()),
                    _ if descriptions.is_empty() => None,
                    _ => joined(english(source, ontology, RDFS_COMMENT).await?),
                })
            },
        }
    }
}

const DCT_DESCRIPTION: &str = "http://purl.org/dc/terms/description";
const RDFS_COMMENT: &str = "http://www.w3.org/2000/01/rdf-schema#comment";
/// Most values of one annotation a discovered front-matter section joins.
const MAX_VALUES: usize = 16;

fn joined(values: Vec<String>) -> Option<String> {
    (!values.is_empty()).then(|| values.join("\n\n"))
}

/// The English or untagged literals of one annotation, in lexical order.
async fn english(
    source: &RevisionView,
    subject: &NamedNode,
    property: &str,
) -> Result<Vec<String>> {
    let mut rows = source
        .objects_by(subject, &NamedNode::new(property)?)
        .await?;
    let mut values = Vec::new(); // bounded: MAX_VALUES.
    while let Some(row) = rows.next().await? {
        if let Term::Literal(value) = &row["value"] &&
            value
                .language()
                .is_none_or(|language| language.starts_with("en"))
        {
            anyhow::ensure!(
                values.len() < MAX_VALUES,
                "{subject} has more than {MAX_VALUES} {property} values"
            );
            values.push(value.value().trim().to_owned());
        }
    }
    values.sort();
    Ok(values)
}
