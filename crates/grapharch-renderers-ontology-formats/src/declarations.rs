//! The declarations of every ontology a site publishes: the reverse mapping
//! types an entity by them when its own document only uses it, as an
//! ontology does with the entities its imports declare.
use {
    super::source::OntologySource,
    anyhow::Result,
    grapharch_rdf_io::{
        owl::{DeclaredProperties, Mapped, OwlReadBounds, OwlReader, OwlToRdf},
        rdf::SourceSyntax,
    },
    iri_rfc3987::Iri,
    owl_rdf_mapping::{DeclaredKinds, vocabulary::VocabularyTable},
    oxrdf::NamedNode,
    std::{collections::HashSet, num::NonZeroUsize},
};

/// The declarations observed across the published ontologies. bounded: one
/// entry per declared entity, never one per statement.
#[derive(Default)]
pub struct OntologyDeclarations {
    table:     VocabularyTable,
    /// The annotation properties well-known vocabularies declare.
    // bounded: the known vocabularies GraphArch ships.
    declared: HashSet<Box<str>>,
    /// The properties of well-known vocabularies that annotate by custom.
    // bounded: the known vocabularies GraphArch ships.
    customary: HashSet<Box<str>>,
}

impl OntologyDeclarations {
    /// No declarations yet.
    pub fn new() -> Self { Self::default() }

    /// No declarations yet, with the annotation properties of well-known
    /// vocabularies: those their vocabulary declares, and those it leaves
    /// untyped. An ontology that annotates with one without declaring it
    /// has it declared in its OWL 2 formats.
    pub fn with_known_annotations<'a>(
        declared: impl IntoIterator<Item = &'a NamedNode>,
        customary: impl IntoIterator<Item = &'a NamedNode>,
    ) -> Self {
        Self {
            table:     VocabularyTable::new(),
            declared:  Self::names(declared),
            customary: Self::names(customary),
        }
    }

    fn names<'a>(
        properties: impl IntoIterator<Item = &'a NamedNode>,
    ) -> HashSet<Box<str>> {
        properties
            .into_iter()
            .map(|property| property.as_str().into())
            .collect()
    }

    /// Observe the declarations of one ontology, streaming its statements.
    pub async fn observe(&mut self, source: &OntologySource<'_>) -> Result<()> {
        let table = &mut self.table;
        match source.syntax {
            SourceSyntax::Rdf(syntax) => {
                let mut reader = source.quads(syntax)?;
                while let Some(quad) = reader.next_model_quad().await? {
                    table.observe(quad.triple());
                }
            },
            SourceSyntax::Owl(syntax) => {
                let bytes = NonZeroUsize::new(source.bytes.len().max(1))
                    .ok_or_else(|| anyhow::anyhow!("empty ontology"))?;
                let bounds = OwlReadBounds::for_document(bytes);
                let declared =
                    DeclaredProperties::read(source.bytes, syntax, bounds)
                        .await?;
                let mut reader = OwlReader::new(
                    source.bytes,
                    syntax,
                    source.base.as_str(),
                    bounds,
                    declared,
                )?;
                let mut mapping = OwlToRdf::new(source.base.as_str());
                while let Some(event) = reader.next_event().await? {
                    if let Mapped::Triples(triples) =
                        mapping.event(&event).await?
                    {
                        for triple in &triples {
                            table.observe(triple);
                        }
                    }
                }
            },
        }
        Ok(())
    }

    /// The kinds the published ontologies declare `entity` as.
    pub(crate) fn kinds(&self, entity: &Iri<String>) -> DeclaredKinds {
        self.table.kinds(entity)
    }

    /// Whether a well-known vocabulary annotates with `property`.
    pub(crate) fn is_known_annotation(&self, property: &Iri<String>) -> bool {
        self.is_declared_annotation(property) ||
            self.customary.contains(property.as_str())
    }

    /// Whether a well-known vocabulary declares `property` as an annotation
    /// property.
    pub(crate) fn is_declared_annotation(
        &self,
        property: &Iri<String>,
    ) -> bool {
        self.declared.contains(property.as_str())
    }
}
