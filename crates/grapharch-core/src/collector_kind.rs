//! Canonical collector definitions, distinct from source-bound uses.
use {
    anyhow::{Result, bail},
    oxrdf::NamedNode,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectorKind {
    RdfFile,
    RdfUrl,
    OwlFile,
    GitRdfFile,
    AbbreviationFile,
    AuthoredUseCases,
    RepositoryPublications,
    DocumentationNavigation,
    PlantUmlFile,
    FletcherFile,
    MarkdownFile,
    SparqlFile,
    W3cPublishedSpecification,
    Image,
    CodeFile,
    MarkdownPage,
    OrcidPerson,
    GitHubContributor,
    HtmlPreamble,
    DataFile,
    DataSchemaFile,
    TabularFile,
    ApiFile,
    SparqlEndpoint,
}
impl CollectorKind {
    pub fn from_node(node: &NamedNode) -> Result<Self> {
        match node.as_str() {
            "https://ekgf.org/ontology/grapharch#RdfFileCollector" => Ok(Self::RdfFile),
            "https://ekgf.org/ontology/grapharch#RdfUrlCollector" => Ok(Self::RdfUrl),
            "https://ekgf.org/ontology/grapharch#OwlFileCollector" => Ok(Self::OwlFile),
            "https://ekgf.org/ontology/grapharch#GitRdfFileCollector" => Ok(Self::GitRdfFile),
            "https://ekgf.org/ontology/grapharch#AbbreviationFileCollector" => Ok(Self::AbbreviationFile),
            "https://ekgf.org/ontology/grapharch#AuthoredUseCasesCollector" => Ok(Self::AuthoredUseCases),
            "https://ekgf.org/ontology/grapharch#RepositoryPublicationsCollector" => Ok(Self::RepositoryPublications),
            "https://ekgf.org/ontology/grapharch#DocumentationNavigationCollector" => Ok(Self::DocumentationNavigation),
            "https://ekgf.org/ontology/grapharch#FletcherFileCollector" => Ok(Self::FletcherFile),
            "https://ekgf.org/ontology/grapharch#PlantUmlFileCollector" => Ok(Self::PlantUmlFile),
            "https://ekgf.org/ontology/grapharch#MarkdownFileCollector" => Ok(Self::MarkdownFile),
            "https://ekgf.org/ontology/grapharch#SparqlFileCollector" => Ok(Self::SparqlFile),
            "https://ekgf.org/ontology/grapharch#W3cPublishedSpecificationCollector" => Ok(Self::W3cPublishedSpecification),
            "https://ekgf.org/ontology/grapharch#ImageCollector" => Ok(Self::Image),
            "https://ekgf.org/ontology/grapharch#CodeFileCollector" => Ok(Self::CodeFile),
            "https://ekgf.org/ontology/grapharch#MarkdownPageCollector" => Ok(Self::MarkdownPage),
            "https://ekgf.org/ontology/grapharch#OrcidPersonCollector" => Ok(Self::OrcidPerson),
            "https://ekgf.org/ontology/grapharch#GitHubContributorCollector" => Ok(Self::GitHubContributor),
            "https://ekgf.org/ontology/grapharch#HtmlPreambleCollector" => Ok(Self::HtmlPreamble),
            "https://ekgf.org/ontology/grapharch#DataFileCollector" => Ok(Self::DataFile),
            "https://ekgf.org/ontology/grapharch#DataSchemaFileCollector" => Ok(Self::DataSchemaFile),
            "https://ekgf.org/ontology/grapharch#TabularFileCollector" => Ok(Self::TabularFile),
            "https://ekgf.org/ontology/grapharch#ApiFileCollector" => Ok(Self::ApiFile),
            "https://ekgf.org/ontology/grapharch#SparqlEndpointCollector" => Ok(Self::SparqlEndpoint),
            _=>bail!("unsupported collectorType IRI {node}"),
        }
    }

    /// Whether the collector reads from an address that its definition
    /// states, asks a service or runs a tool. Only the project's own
    /// definitions may use one.
    pub fn needs_trust(self) -> bool {
        match self {
            Self::RdfUrl |
            Self::GitRdfFile |
            Self::RepositoryPublications |
            Self::W3cPublishedSpecification |
            Self::Image |
            Self::PlantUmlFile |
            Self::FletcherFile |
            Self::SparqlEndpoint |
            Self::OrcidPerson |
            Self::GitHubContributor => true,
            Self::RdfFile |
            Self::OwlFile |
            Self::AbbreviationFile |
            Self::AuthoredUseCases |
            Self::DocumentationNavigation |
            Self::MarkdownFile |
            Self::SparqlFile |
            Self::DataFile |
            Self::DataSchemaFile |
            Self::TabularFile |
            Self::ApiFile |
            Self::CodeFile |
            Self::MarkdownPage |
            Self::HtmlPreamble => false,
        }
    }

    /// Whether the collector contributes the statements of an RDF or OWL
    /// document as they are: data, which defines nothing of the project.
    pub fn reads_graph_data(self) -> bool {
        matches!(
            self,
            Self::RdfFile |
                Self::OwlFile |
                Self::RdfUrl |
                Self::GitRdfFile |
                Self::SparqlEndpoint
        )
    }

    /// Person collectors read references from already collected
    /// contributions, so they run after the source collectors of a build.
    pub fn reads_collected_people(self) -> bool {
        matches!(self, Self::OrcidPerson | Self::GitHubContributor)
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        grapharch_rdf_io::rdf::RdfDocument,
        oxrdf::{NamedOrBlankNode, Term},
    };

    const COLLECTOR: &str = "https://ekgf.org/ontology/grapharch#Collector";
    const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

    #[tokio::test]
    async fn every_catalogued_collector_definition_is_supported() -> Result<()>
    {
        let mut count = 0;
        let catalogue = RdfDocument::turtle(
            include_str!("../ontology/collectors.ttl"),
            "urn:test:collectors",
        );
        for quad in catalogue.quads().await? {
            if quad.predicate.as_str() == TYPE &&
                quad.object ==
                    Term::NamedNode(NamedNode::new_unchecked(COLLECTOR))
            {
                let NamedOrBlankNode::NamedNode(node) = quad.subject else {
                    bail!("a collector definition must be an IRI")
                };
                CollectorKind::from_node(&node)?;
                count += 1;
            }
        }
        assert_eq!(count, 24);
        Ok(())
    }

    #[test]
    fn fletcher_is_an_explicit_diagram_collector() -> Result<()> {
        let kind = CollectorKind::from_node(&crate::namespace::term(
            "FletcherFileCollector",
        ))?;
        assert!(!kind.reads_collected_people());
        Ok(())
    }
}
