//! The declarations the reverse mapping types an ontology's entities by:
//! those of every published ontology, and those its downloads add.
use {
    super::{
        annotation_use::AnnotationUse,
        declarations::OntologyDeclarations,
    },
    iri_rfc3987::Iri,
    owl_rdf_mapping::{
        DeclarationLookup,
        DeclaredKinds,
        MappingError,
        vocabulary::VocabularyTable,
    },
    owl_structural_model::EntityKind,
    std::{collections::BTreeSet, convert::Infallible, fmt},
};

/// The most undeclared terms a reason names.
const NAMED_TERMS: usize = 50;

/// The declarations of the site with the added annotation properties.
pub(crate) struct Typing<'a> {
    site:  &'a OntologyDeclarations,
    added: VocabularyTable,
}

impl<'a> Typing<'a> {
    pub(crate) fn new(
        site: &'a OntologyDeclarations,
        annotations: &[Iri<String>],
    ) -> Self {
        let mut added = VocabularyTable::new();
        for property in annotations {
            added.declare(
                property,
                DeclaredKinds::empty().with(EntityKind::AnnotationProperty),
            );
        }
        Self { site, added }
    }
}

impl DeclarationLookup for Typing<'_> {
    type Error = Infallible;

    async fn declared_kinds(
        &self,
        entity: &Iri<String>,
    ) -> Result<DeclaredKinds, Infallible> {
        Ok(self.site.kinds(entity).union(self.added.kinds(entity)))
    }
}

/// The statements of an ontology that have no OWL 2 form, by their cause.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refusals {
    /// The classes, properties and datatypes used without a declaration.
    // bounded: the terms of one collected source.
    undeclared: BTreeSet<String>,
    /// How many statements are refused for another cause, and the first.
    other:      Option<(u64, String)>,
}

impl Refusals {
    /// Whether every statement has an OWL 2 form.
    pub(crate) fn is_empty(&self) -> bool {
        self.undeclared.is_empty() && self.other.is_none()
    }

    /// Add the refusal of one statement.
    pub(crate) fn add(&mut self, error: MappingError, used: &AnnotationUse) {
        if let MappingError::PropertyTyping { property: term, .. } |
        MappingError::ClassTyping(term) |
        MappingError::DatatypeTyping(term) = &error &&
            Iri::parse(term.as_str()).is_ok_and(|term| {
                used.kinds(&term.to_owned()) == DeclaredKinds::empty()
            })
        {
            self.undeclared.insert(term.clone());
            return;
        }
        self.other.get_or_insert_with(|| (0, error.to_string())).0 += 1;
    }
}

impl fmt::Display for Refusals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.undeclared.is_empty() {
            f.write_str("it uses ")?;
            for (index, term) in
                self.undeclared.iter().take(NAMED_TERMS).enumerate()
            {
                if index > 0 {
                    f.write_str(", ")?;
                }
                write!(f, "<{term}>")?;
            }
            if let Some(more) = self
                .undeclared
                .len()
                .checked_sub(NAMED_TERMS)
                .filter(|more| *more > 0)
            {
                write!(f, " and {more} more terms")?;
            }
            f.write_str(" without declaring what they are")?;
        }
        if let Some((count, first)) = &self.other {
            if !self.undeclared.is_empty() {
                f.write_str(", and ")?;
            }
            match count {
                1 => write!(f, "one statement has no OWL 2 form: {first}")?,
                _ => {
                    write!(
                        f,
                        "{count} statements have no OWL 2 form, the first \
                         because: {first}"
                    )?
                },
            }
        }
        Ok(())
    }
}
