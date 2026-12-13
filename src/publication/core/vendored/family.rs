//! The vocabulary families and modules of the shipped registry, which group
//! ontologies for their PDFs: FIBO by module namespace, the OMG Commons and
//! EKGF libraries by the known vocabularies that name them.
use {
    super::registry::Registry,
    crate::publication::core::pdf_name::Slug,
    oxrdf::NamedNode,
};

/// A published library of related vocabularies, such as FIBO.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VocabularyFamily {
    pub(crate) node:  NamedNode,
    pub(crate) label: String,
    pub(crate) slug:  Slug,
}

/// A module of a family, whose ontologies share an IRI namespace.
#[derive(Clone, Debug)]
pub(crate) struct VocabularyModule {
    pub(crate) node:      NamedNode,
    pub(crate) label:     String,
    pub(crate) slug:      Slug,
    pub(crate) namespace: String,
    pub(crate) family:    NamedNode,
}

/// Where an ontology sits in a family: its family, and the module that
/// groups it below the family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FamilyPlacement {
    pub(crate) family: VocabularyFamily,
    /// The module node, label and slug; a known vocabulary of a family
    /// without modules is a module of its own.
    pub(crate) module: (NamedNode, String, Slug),
}

impl Registry {
    /// The family and module of `ontology`, if the registry places it in
    /// one: by the longest module namespace its IRI starts with, else by the
    /// family of the known vocabulary it is.
    pub(crate) fn placement(
        &self,
        ontology: &NamedNode,
    ) -> anyhow::Result<Option<FamilyPlacement>> {
        let module = self
            .modules
            .iter()
            .filter(|module| ontology.as_str().starts_with(&module.namespace))
            .max_by_key(|module| module.namespace.len());
        if let Some(module) = module {
            return Ok(Some(FamilyPlacement {
                family: self.family(&module.family)?.clone(),
                module: (
                    module.node.clone(),
                    module.label.clone(),
                    module.slug.clone(),
                ),
            }));
        }
        let Some(vocabulary) = self.by_ontology(ontology) else {
            return Ok(None)
        };
        let Some(family) = &vocabulary.family else {
            return Ok(None)
        };
        Ok(Some(FamilyPlacement {
            family: self.family(family)?.clone(),
            module: (
                vocabulary.node.clone(),
                vocabulary.label.clone(),
                Slug::from_text(&vocabulary.prefix)?,
            ),
        }))
    }

    fn family(&self, node: &NamedNode) -> anyhow::Result<&VocabularyFamily> {
        self.families
            .iter()
            .find(|family| &family.node == node)
            .ok_or_else(|| {
                anyhow::anyhow!("{node} is not a ga:VocabularyFamily")
            })
    }
}
