//! Which kind of model an RDF file declares, and the section of its pages.
use {
    anyhow::Result,
    grapharch_core::{dataset::identity, namespace::term, view::RevisionView},
    oxrdf::NamedNode,
};

/// The kind of model an RDF file declares, in precedence order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModelKind {
    Ontology,
    /// An ontology that is a copy of an external vocabulary; never
    /// detected from content, only decided by its provenance.
    VendoredOntology,
    Shapes,
    Taxonomy,
}

impl ModelKind {
    /// The classes whose instances make a file this kind of model.
    fn classes(self) -> &'static [&'static str] {
        match self {
            Self::Ontology | Self::VendoredOntology => {
                &["http://www.w3.org/2002/07/owl#Ontology"]
            },
            Self::Shapes => {
                &[
                    "http://www.w3.org/ns/shacl#NodeShape",
                    "http://www.w3.org/ns/shacl#PropertyShape",
                ]
            },
            Self::Taxonomy => {
                &["http://www.w3.org/2004/02/skos/core#ConceptScheme"]
            },
        }
    }

    pub fn section(self) -> NamedNode {
        term(match self {
            Self::Ontology => "OntologiesSection",
            Self::VendoredOntology => "VendoredOntologiesSection",
            Self::Shapes => "ShapesSection",
            Self::Taxonomy => "TaxonomiesSection",
        })
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Ontology => "Ontologies",
            Self::VendoredOntology => "Vendored ontologies",
            Self::Shapes => "Shapes",
            Self::Taxonomy => "Taxonomies",
        }
    }

    pub fn route(self) -> &'static str {
        match self {
            Self::Ontology => "data/ontologies/",
            Self::VendoredOntology => "data/vendored-ontologies/",
            Self::Shapes => "data/shapes/",
            Self::Taxonomy => "data/taxonomies/",
        }
    }

    pub fn index(self, project: &NamedNode) -> NamedNode {
        identity("quick-rdf-model-index", &[
            project.as_str(),
            self.route(),
        ])
    }

    /// The kind of model the file primarily declares, if any, with the
    /// resource that names the page. A file whose SHACL shapes outnumber its
    /// OWL classes and properties is a shape set, even if it also declares
    /// an ontology; otherwise an ontology comes first, then shapes, then a
    /// taxonomy. A file that declares classes or properties without an
    /// `owl:Ontology` is a vocabulary: an ontology without a naming resource.
    pub async fn of(
        source: &RevisionView,
    ) -> Result<Option<(Self, Option<NamedNode>)>> {
        let ontology = first(source, Self::Ontology.classes()).await?;
        let shapes = count(source, Self::Shapes.classes()).await?;
        let terms = count(source, &OWL_TERMS).await?;
        if shapes > 0 && (ontology.is_none() || shapes > terms) {
            let root = match ontology {
                Some(ontology) => ontology,
                None => {
                    first(source, Self::Shapes.classes())
                        .await?
                        .expect("counted shapes exist")
                },
            };
            return Ok(Some((Self::Shapes, Some(root))));
        }
        if let Some(ontology) = ontology {
            return Ok(Some((Self::Ontology, Some(ontology))));
        }
        if let Some(scheme) = first(source, Self::Taxonomy.classes()).await? {
            return Ok(Some((Self::Taxonomy, Some(scheme))));
        }
        Ok((count(source, &VOCABULARY_TERMS).await? > 0)
            .then_some((Self::Ontology, None)))
    }
}

/// The classes of terms a vocabulary declares, with or without an ontology
/// header.
const VOCABULARY_TERMS: [&str; 7] = [
    "http://www.w3.org/2002/07/owl#Class",
    "http://www.w3.org/2000/01/rdf-schema#Class",
    "http://www.w3.org/2002/07/owl#ObjectProperty",
    "http://www.w3.org/2002/07/owl#DatatypeProperty",
    "http://www.w3.org/2002/07/owl#AnnotationProperty",
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#Property",
    "http://www.w3.org/2000/01/rdf-schema#Datatype",
];

/// The classes of OWL terms an ontology defines.
const OWL_TERMS: [&str; 4] = [
    "http://www.w3.org/2002/07/owl#Class",
    "http://www.w3.org/2002/07/owl#ObjectProperty",
    "http://www.w3.org/2002/07/owl#DatatypeProperty",
    "http://www.w3.org/2002/07/owl#AnnotationProperty",
];

fn values(classes: &[&str]) -> String {
    classes
        .iter()
        .map(|class| format!("<{class}>"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first named instance of any of `classes`.
async fn first(
    source: &RevisionView,
    classes: &[&str],
) -> Result<Option<NamedNode>> {
    let mut rows = source
        .dataset()
        .select(format!(
            "SELECT ?s WHERE {{ VALUES ?class {{ {} }} {} FILTER(isIRI(?s)) \
             }} ORDER BY ?s LIMIT 1",
            values(classes),
            source.contribution_pattern("?s a ?class", 0)
        ))
        .await?;
    Ok(match rows.next().await? {
        Some(row) => {
            match &row["s"] {
                oxrdf::Term::NamedNode(node) => Some(node.clone()),
                _ => None,
            }
        },
        None => None,
    })
}

/// How many distinct subjects are instances of any of `classes`.
async fn count(source: &RevisionView, classes: &[&str]) -> Result<u64> {
    let mut rows = source
        .dataset()
        .select(format!(
            "SELECT (COUNT(DISTINCT ?s) AS ?n) WHERE {{ VALUES ?class {{ {} \
             }} {} }}",
            values(classes),
            source.contribution_pattern("?s a ?class", 0)
        ))
        .await?;
    match rows.next().await?.as_ref().map(|row| &row["n"]) {
        Some(oxrdf::Term::Literal(n)) => Ok(n.value().parse()?),
        _ => Ok(0),
    }
}
