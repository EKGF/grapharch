//! Reading the shipped registry's RDF into typed vocabularies.
use {
    super::{
        canonical::CanonicalHash,
        family::{VocabularyFamily, VocabularyModule},
        registry::{Distribution, KnownVersion, KnownVocabulary, Registry},
        term_digest::TermDigests,
    },
    anyhow::{Context, Result, bail},
    grapharch_core::{
        namespace::{RDF_TYPE, term},
        pdf_name::Slug,
        repository::forge::ForgeRepository,
    },
    grapharch_rdf_io::rdf::RdfDocument,
    oxrdf::{Graph, NamedNode, NamedOrBlankNodeRef, Term, TermRef},
};

const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const DCT: &str = "http://purl.org/dc/terms/";
const OWL: &str = "http://www.w3.org/2002/07/owl#";
const VANN: &str = "http://purl.org/vocab/vann/";

impl Registry {
    /// The registry the Turtle `descriptions` and generated `digests` state.
    pub(crate) async fn parse(
        descriptions: &str,
        digests: &str,
    ) -> Result<Self> {
        // bounded: the registry's own statements.
        let mut graph = Graph::new();
        for (source, base) in [
            (descriptions, "urn:grapharch:known-vocabularies"),
            (digests, "urn:grapharch:known-vocabulary-digests"),
        ] {
            let mut statements = RdfDocument::turtle(source, base).reader()?;
            while let Some(quad) = statements
                .next_quad()
                .await
                .context("known vocabulary registry")?
            {
                graph.insert(&quad.into());
            }
        }
        let reader = Reader { graph: &graph };
        let mut vocabularies = Vec::new();
        for node in reader.typed(&term("KnownVocabulary")) {
            vocabularies.push(
                reader
                    .vocabulary(&node)
                    .with_context(|| format!("known vocabulary {node}"))?,
            );
        }
        vocabularies.sort_by(|a, b| a.node.cmp(&b.node));
        let mut families = Vec::new();
        for node in reader.typed(&term("VocabularyFamily")) {
            families.push(VocabularyFamily {
                label: reader.required_text(&node, &iri(RDFS_LABEL))?,
                slug: Slug::from_text(
                    &reader.required_text(&node, &term("slug"))?,
                )?,
                node,
            });
        }
        let mut modules = Vec::new();
        for node in reader.typed(&term("VocabularyModule")) {
            modules.push(VocabularyModule {
                label: reader.required_text(&node, &iri(RDFS_LABEL))?,
                slug: Slug::from_text(
                    &reader.required_text(&node, &term("slug"))?,
                )?,
                namespace: reader
                    .required_text(&node, &term("moduleNamespace"))?,
                family: reader.required_node(&node, &term("moduleFamily"))?,
                node,
            });
        }
        families.sort_by(|a, b| a.node.cmp(&b.node));
        modules.sort_by(|a, b| a.node.cmp(&b.node));
        let registry = Self { vocabularies, families, modules };
        registry.check_families()?;
        Ok(registry)
    }
}

impl Registry {
    /// Every module and family-grouped vocabulary names a registered family.
    fn check_families(&self) -> Result<()> {
        let families = self
            .vocabularies
            .iter()
            .filter_map(|vocabulary| vocabulary.family.as_ref())
            .chain(self.modules.iter().map(|module| &module.family));
        for family in families {
            if !self.families.iter().any(|known| &known.node == family) {
                bail!("{family} is not a ga:VocabularyFamily");
            }
        }
        Ok(())
    }
}

struct Reader<'a> {
    graph: &'a Graph,
}

fn iri(value: &str) -> NamedNode { NamedNode::new_unchecked(value) }

impl Reader<'_> {
    fn typed(&self, class: &NamedNode) -> Vec<NamedNode> {
        self.graph
            .subjects_for_predicate_object(&iri(RDF_TYPE), class)
            .filter_map(|subject| {
                match subject {
                    NamedOrBlankNodeRef::NamedNode(node) => {
                        Some(node.into_owned())
                    },
                    NamedOrBlankNodeRef::BlankNode(_) => None,
                }
            })
            .collect()
    }

    fn all(&self, subject: &NamedNode, predicate: &NamedNode) -> Vec<Term> {
        let mut values: Vec<Term> = self
            .graph
            .objects_for_subject_predicate(subject, predicate)
            .map(TermRef::into_owned)
            .collect();
        values.sort_by_cached_key(ToString::to_string);
        values
    }

    fn one(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Option<Term>> {
        let mut values = self.all(subject, predicate);
        match values.len() {
            0 | 1 => Ok(values.pop()),
            _ => bail!("{subject} has more than one {predicate}"),
        }
    }

    fn text(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Option<String>> {
        match self.one(subject, predicate)? {
            None => Ok(None),
            Some(Term::Literal(value)) => Ok(Some(value.value().to_owned())),
            Some(other) => {
                bail!("{subject} {predicate} must be a literal, not {other}")
            },
        }
    }

    fn node(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Option<NamedNode>> {
        match self.one(subject, predicate)? {
            None => Ok(None),
            Some(Term::NamedNode(value)) => Ok(Some(value)),
            Some(other) => {
                bail!("{subject} {predicate} must be an IRI, not {other}")
            },
        }
    }

    fn required_text(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<String> {
        self.text(subject, predicate)?
            .with_context(|| format!("{subject} has no {predicate}"))
    }

    fn required_node(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<NamedNode> {
        self.node(subject, predicate)?
            .with_context(|| format!("{subject} has no {predicate}"))
    }

    fn nodes(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Vec<NamedNode>> {
        let mut nodes = Vec::new();
        for value in self.all(subject, predicate) {
            let Term::NamedNode(value) = value else {
                bail!("{subject} {predicate} must be an IRI")
            };
            nodes.push(value);
        }
        if nodes.is_empty() {
            bail!("{subject} has no {predicate}");
        }
        Ok(nodes)
    }

    fn vocabulary(&self, node: &NamedNode) -> Result<KnownVocabulary> {
        let publisher =
            self.required_node(node, &iri(&format!("{DCT}publisher")))?;
        let mut namespaces = Vec::new();
        for value in self.all(
            node,
            &iri(&format!("{VANN}preferredNamespaceUri")),
        ) {
            let Term::Literal(value) = value else {
                bail!("vann:preferredNamespaceUri must be a literal")
            };
            namespaces.push(value.value().to_owned());
        }
        if namespaces.is_empty() {
            bail!("no vann:preferredNamespaceUri");
        }
        let authoritative = match self
            .node(node, &term("authoritativeSource"))?
        {
            None => None,
            Some(url) => {
                Some(
                    ForgeRepository::from_remote(url.as_str())?.with_context(
                        || format!("{url} is not a forge repository"),
                    )?,
                )
            },
        };
        let mut versions = Vec::new();
        for version in self.all(node, &term("knownVersion")) {
            let Term::NamedNode(version) = version else {
                bail!("ga:knownVersion must be an IRI")
            };
            versions.push(self.version(&version)?);
        }
        if versions.is_empty() {
            bail!("no ga:knownVersion");
        }
        versions
            .sort_by(|a, b| b.issued.cmp(&a.issued).then(a.node.cmp(&b.node)));
        let mut annotations = Vec::new();
        for property in self.all(node, &term("knownAnnotationProperty")) {
            let Term::NamedNode(property) = property else {
                bail!("ga:knownAnnotationProperty must be an IRI")
            };
            annotations.push(property);
        }
        if let Some(foreign) = annotations.iter().find(|property| {
            !namespaces
                .iter()
                .any(|namespace| property.as_str().starts_with(namespace))
        }) {
            bail!("{foreign} is not in a namespace of the vocabulary");
        }
        Ok(KnownVocabulary {
            label: self.required_text(node, &iri(RDFS_LABEL))?,
            ontologies: self.nodes(node, &term("knownOntology"))?,
            prefix: self.required_text(
                node,
                &iri(&format!("{VANN}preferredNamespacePrefix")),
            )?,
            specification: self
                .required_node(node, &term("specificationDocument"))?,
            anchor_template: self.text(node, &term("termAnchorTemplate"))?,
            publisher: self.required_text(&publisher, &iri(RDFS_LABEL))?,
            license: self
                .required_node(node, &iri(&format!("{DCT}license")))?,
            family: self.node(node, &term("vocabularyFamily"))?,
            node: node.clone(),
            namespaces,
            authoritative,
            annotations,
            declares: self
                .text(node, &term("declaresAnnotationProperties"))?
                .is_some_and(|value| value == "true"),
            versions,
        })
    }

    fn version(&self, node: &NamedNode) -> Result<KnownVersion> {
        let mut distributions = Vec::new();
        for distribution in self.all(node, &term("distribution")) {
            let Term::NamedNode(distribution) = distribution else {
                bail!("ga:distribution must be an IRI")
            };
            distributions.push(Distribution {
                retrieved: self
                    .required_node(&distribution, &term("retrievedFrom"))?,
                hash:      self
                    .text(&distribution, &term("canonicalHash"))?
                    .map(|hash| CanonicalHash::try_new(&hash))
                    .transpose()?,
                terms:     TermDigests::parse(
                    &self
                        .text(&distribution, &term("termDigests"))?
                        .unwrap_or_default(),
                )?,
                node:      distribution,
            });
        }
        Ok(KnownVersion {
            label: self
                .required_text(node, &iri(&format!("{OWL}versionInfo")))?,
            version_iri: self.node(node, &iri(&format!("{OWL}versionIRI")))?,
            issued: self.text(node, &iri(&format!("{DCT}issued")))?,
            node: node.clone(),
            distributions,
        })
    }
}
