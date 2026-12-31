//! The kinds of data file a repository holds: what the data collector
//! recognises a file to be, and what the Datasets section groups by.
use {
    crate::{dataset::identity, namespace::term},
    oxrdf::NamedNode,
};

/// What a data file is, beyond its format. A file has exactly one kind: a
/// recognised purpose, or else the family of its format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DistributionKind {
    /// An OpenAPI, Swagger or AsyncAPI description.
    ApiDescription,
    /// An AWS CloudFormation template, or the parameters or tags of one.
    CloudFormation,
    /// Settings of a tool or an application.
    Configuration,
    /// Any other JSON or JSON Lines file.
    JsonDocument,
    /// A file in an RDF syntax.
    RdfData,
    /// Rows and columns: CSV, TSV, Parquet, a spreadsheet, Avro or ORC.
    Table,
    /// Any other XML file.
    XmlDocument,
}

impl DistributionKind {
    /// Every kind, in the order of their labels.
    pub const ALL: [Self; 7] = [
        Self::ApiDescription,
        Self::CloudFormation,
        Self::Configuration,
        Self::JsonDocument,
        Self::RdfData,
        Self::Table,
        Self::XmlDocument,
    ];
    /// The route that every kind's page is below. It is beside the routes
    /// of the files, which mirror repository paths, so that no file can
    /// take a kind's route.
    const ROUTE: &'static str = "data/dataset-kinds/";

    fn local(self) -> &'static str {
        match self {
            Self::ApiDescription => "ApiDescriptionKind",
            Self::CloudFormation => "CloudFormationKind",
            Self::Configuration => "ConfigurationKind",
            Self::JsonDocument => "JsonDocumentKind",
            Self::RdfData => "RdfDataKind",
            Self::Table => "TableKind",
            Self::XmlDocument => "XmlDocumentKind",
        }
    }

    /// The `ga:DistributionKind` individual.
    pub fn iri(self) -> NamedNode { term(self.local()) }

    /// The kind that `iri` names, if it names one.
    pub fn from_iri(iri: &NamedNode) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.iri() == *iri)
    }

    /// The name of the group of files of this kind.
    pub fn label(self) -> &'static str {
        match self {
            Self::ApiDescription => "API descriptions",
            Self::CloudFormation => "CloudFormation",
            Self::Configuration => "Configuration",
            Self::JsonDocument => "JSON documents",
            Self::RdfData => "RDF data",
            Self::Table => "Tables",
            Self::XmlDocument => "XML documents",
        }
    }

    /// What the files of this kind are, in one sentence.
    pub fn description(self) -> &'static str {
        match self {
            Self::ApiDescription => {
                "OpenAPI, Swagger and AsyncAPI descriptions of the interfaces \
                 the repository offers or uses."
            },
            Self::CloudFormation => {
                "AWS CloudFormation templates, and the parameter and tag files \
                 of their stacks."
            },
            Self::Configuration => {
                "Settings of the repository's tools and applications."
            },
            Self::JsonDocument => {
                "JSON and JSON Lines files of no more specific kind."
            },
            Self::RdfData => {
                "Files in an RDF syntax that declare no ontology, taxonomy or \
                 shapes of their own."
            },
            Self::Table => {
                "Rows and columns: CSV, TSV, Parquet, spreadsheet, Avro and \
                 ORC files."
            },
            Self::XmlDocument => "XML files of no more specific kind.",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::ApiDescription => "api-descriptions",
            Self::CloudFormation => "cloudformation",
            Self::Configuration => "configuration",
            Self::JsonDocument => "json-documents",
            Self::RdfData => "rdf-data",
            Self::Table => "tables",
            Self::XmlDocument => "xml-documents",
        }
    }

    /// The route of the page that lists the files of this kind.
    pub fn route(self) -> String { format!("{}{}/", Self::ROUTE, self.slug()) }

    /// The page of `project` that lists the files of this kind, which is
    /// the parent of each of their pages in the Datasets sidebar.
    pub fn page(self, project: &str) -> NamedNode {
        identity("dataset-kind-page", &[project, self.slug()])
    }
}

#[cfg(test)]
mod tests {
    use {super::DistributionKind, std::collections::BTreeSet};

    #[test]
    fn every_kind_has_its_own_iri_label_and_route() {
        let all = DistributionKind::ALL;
        for kind in all {
            assert_eq!(
                DistributionKind::from_iri(&kind.iri()),
                Some(kind)
            );
        }
        let labels: Vec<_> = all.iter().map(|kind| kind.label()).collect();
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        assert_eq!(labels, sorted, "ALL follows the labels");
        let routes: BTreeSet<_> = all.iter().map(|kind| kind.route()).collect();
        assert_eq!(routes.len(), all.len());
    }
}
