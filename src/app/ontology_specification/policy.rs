//! What an ontology specification requires of its source: a configured
//! `ga:ontologySource` declares its namespace and front matter explicitly; an
//! ontology a zero-configuration build discovers is published with what it
//! declares, and an absent annotation omits its section rather than failing.
use {
    super::structure,
    anyhow::{Result, bail},
    grapharch_core::view::RevisionView,
    grapharch_documentor_support::{
        description,
        namespace_bindings::NamespaceBindings,
    },
    oxrdf::{NamedNode, Term},
    std::collections::BTreeSet,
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
    /// annotation gaps instead of failing the build. The abstract is what
    /// the first of `grapharch_core::ONTOLOGY_DESCRIPTIONS` that the ontology
    /// has says; `status` is the generator's own statement of what the
    /// document is.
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
                if kind == "status" {
                    return Ok(Some(status.to_owned()));
                }
                let mut stated =
                    descriptions(source, ontology).await?.into_iter();
                let first = stated.next();
                Ok(if kind == "abstract" {
                    // The W3C front matter needs an Abstract; an ontology
                    // that describes itself nowhere shows the gap there, as
                    // the document does for terms.
                    Some(first.unwrap_or_else(|| {
                        tracing::warn!(
                            code = "ontology-without-description",
                            %ontology,
                            "the ontology declares no English description, \
                             such as dct:abstract, dct:description or \
                             rdfs:comment"
                        );
                        format!(
                            "*{ontology} declares no English description, \
                             such as `dct:abstract`, `dct:description` or \
                             `rdfs:comment`.*"
                        )
                    }))
                } else {
                    joined(stated.collect()) // bounded: ONTOLOGY_DESCRIPTIONS.
                })
            },
        }
    }
}

const RDFS_COMMENT: &str = "http://www.w3.org/2000/01/rdf-schema#comment";
/// Most values of one annotation a discovered front-matter section joins.
const MAX_VALUES: usize = 16;

fn joined(values: Vec<String>) -> Option<String> {
    (!values.is_empty()).then(|| values.join("\n\n"))
}

/// What `ontology` says of itself, by property, without what an earlier
/// property says too.
async fn descriptions(
    source: &RevisionView,
    ontology: &NamedNode,
) -> Result<Vec<String>> {
    let mut seen = BTreeSet::new(); // bounded: MAX_VALUES per property.
    let mut stated = Vec::new(); // bounded: ONTOLOGY_DESCRIPTIONS.
    for property in grapharch_core::ONTOLOGY_DESCRIPTIONS {
        let mut values = english(source, ontology, property).await?;
        values.retain(|value| !value.is_empty() && seen.insert(value.clone()));
        stated.extend(joined(values));
    }
    Ok(stated)
}

/// The English or untagged literals of one annotation of `subject` itself,
/// without those of a page about it, in lexical order.
async fn english(
    source: &RevisionView,
    subject: &NamedNode,
    property: &str,
) -> Result<Vec<String>> {
    let mut values = Vec::new(); // bounded: MAX_VALUES.
    for value in source
        .values_beside_page(subject, &NamedNode::new(property)?)
        .await?
    {
        if let Term::Literal(value) = &value &&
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
