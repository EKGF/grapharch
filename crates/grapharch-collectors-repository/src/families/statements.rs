//! The statements of one small Turtle file that a repository holds.
use {
    anyhow::{Result, ensure},
    grapharch_core::{namespace::RDF_TYPE, repository::forge::ForgeRepository},
    grapharch_rdf_io::rdf::RdfDocument,
    oxrdf::{NamedNode, NamedOrBlankNode, NamedOrBlankNodeRef, Quad, Term},
};

/// The most statements read from one file.
const MAX_STATEMENTS: usize = 50_000;

pub(super) const ARTGOV: &str =
    "https://ekgf.org/ontology/artifact-governance#";

// bounded: MAX_STATEMENTS.
#[derive(Default)]
pub(super) struct Statements(Vec<Quad>);

impl Statements {
    pub(super) async fn parse(text: &str, base: &str) -> Result<Self> {
        let mut quads = Vec::new(); // bounded: MAX_STATEMENTS.
        let mut reader = RdfDocument::turtle(text, base).reader()?;
        while let Some(quad) = reader.next_quad().await? {
            ensure!(
                quads.len() < MAX_STATEMENTS,
                "more than {MAX_STATEMENTS} statements"
            );
            quads.push(quad);
        }
        Ok(Self(quads))
    }

    #[cfg(test)]
    pub(super) fn into_quads(self) -> Vec<Quad> { self.0 }

    /// The named resources of the type `class`, in IRI order.
    pub(super) fn instances(&self, class: &str) -> Vec<NamedNode> {
        self.of_type(class)
            .iter()
            .filter_map(Self::named)
            .cloned()
            .collect() // bounded: MAX_STATEMENTS.
    }

    /// The resources of the type `class`, also those without a name.
    pub(super) fn of_type(&self, class: &str) -> Vec<NamedOrBlankNode> {
        let mut found: Vec<NamedOrBlankNode> = self
            .0
            .iter()
            .filter(|quad| {
                quad.predicate.as_str() == RDF_TYPE &&
                    matches!(&quad.object, Term::NamedNode(node) if node.as_str() == class)
            })
            .map(|quad| quad.subject.clone())
            .collect(); // bounded: MAX_STATEMENTS.
        found.sort_by_key(ToString::to_string);
        found.dedup();
        found
    }

    /// The spellings of `repository`'s address that the file describes.
    pub(super) fn spellings(
        &self,
        repository: &ForgeRepository,
    ) -> Vec<NamedNode> {
        let mut found: Vec<NamedNode> = self
            .0
            .iter()
            .filter_map(|quad| Self::named(&quad.subject))
            .filter(|subject| {
                ForgeRepository::from_remote(subject.as_str())
                    .ok()
                    .flatten()
                    .is_some_and(|named| named.same_repository(repository))
            })
            .cloned()
            .collect(); // bounded: MAX_STATEMENTS.
        found.sort();
        found.dedup();
        found
    }

    /// The statements about the named resources that `wanted` accepts.
    pub(super) fn about<'a>(
        &'a self,
        wanted: impl Fn(&NamedNode) -> bool + 'a,
    ) -> impl Iterator<Item = &'a Quad> {
        self.0
            .iter()
            .filter(move |quad| Self::named(&quad.subject).is_some_and(&wanted))
    }

    fn named(subject: &NamedOrBlankNode) -> Option<&NamedNode> {
        match subject {
            NamedOrBlankNode::NamedNode(node) => Some(node),
            NamedOrBlankNode::BlankNode(_) => None,
        }
    }

    fn objects<'a>(
        &'a self,
        subject: impl Into<NamedOrBlankNodeRef<'a>>,
        predicate: &'a str,
    ) -> impl Iterator<Item = &'a Term> {
        let subject = subject.into();
        self.0.iter().filter_map(move |quad| {
            (quad.predicate.as_str() == predicate &&
                quad.subject.as_ref() == subject)
                .then_some(&quad.object)
        })
    }

    pub(super) fn nodes<'a>(
        &'a self,
        subject: impl Into<NamedOrBlankNodeRef<'a>>,
        predicate: &'a str,
    ) -> impl Iterator<Item = &'a NamedNode> {
        self.objects(subject, predicate).filter_map(|object| {
            match object {
                Term::NamedNode(node) => Some(node),
                _ => None,
            }
        })
    }

    /// The resources that `predicate` leads to, also those without a name.
    pub(super) fn resources<'a>(
        &'a self,
        subject: impl Into<NamedOrBlankNodeRef<'a>>,
        predicate: &'a str,
    ) -> impl Iterator<Item = NamedOrBlankNode> {
        self.objects(subject, predicate).filter_map(|object| {
            match object {
                Term::NamedNode(node) => Some(node.clone().into()),
                Term::BlankNode(node) => Some(node.clone().into()),
                _ => None,
            }
        })
    }

    /// The text of `predicate`: English or without a language, else the first
    /// of the others.
    pub(super) fn text<'a>(
        &'a self,
        subject: impl Into<NamedOrBlankNodeRef<'a>>,
        predicate: &'a str,
    ) -> Option<String> {
        self.objects(subject, predicate)
            .filter_map(|object| {
                match object {
                    Term::Literal(text) => Some(text),
                    _ => None,
                }
            })
            .filter(|text| !text.value().trim().is_empty())
            .min_by_key(|text| {
                let language = text.language().unwrap_or("en");
                (
                    language != "en" && !language.starts_with("en-"),
                    language.to_owned(),
                    text.value().to_owned(),
                )
            })
            .map(|text| text.value().trim().to_owned())
    }

    /// The value of `predicate` as text, whether a literal or an IRI.
    pub(super) fn address<'a>(
        &'a self,
        subject: impl Into<NamedOrBlankNodeRef<'a>>,
        predicate: &'a str,
    ) -> Option<String> {
        let subject = subject.into();
        self.text(subject, predicate).or_else(|| {
            self.nodes(subject, predicate)
                .map(|node| node.as_str().to_owned())
                .min()
        })
    }
}
