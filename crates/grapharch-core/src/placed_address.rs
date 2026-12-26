//! The address of something that a website makes and that has no page of its
//! own in the graph, such as a topic of the Repository chapter or the PDF.
//! It is chosen when the pages of the website are placed; a renderer only
//! reads it.
use {
    crate::{dataset::identity, namespace::term, view::RevisionView},
    anyhow::{Result, bail},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

/// The usual address, and the one that it has instead when an authored page
/// has the usual one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedAddress {
    usual: String,
    moved: Option<String>,
}

impl PlacedAddress {
    /// Publish at `published` what is usually at `usual`.
    pub fn new(usual: String, published: String) -> Self {
        let moved = (published != usual).then_some(published);
        Self { usual, moved }
    }

    /// The address without authored pages.
    pub fn usual(&self) -> &str { &self.usual }

    /// The address in the website.
    pub fn published(&self) -> &str {
        self.moved.as_deref().unwrap_or(&self.usual)
    }

    /// Whether an authored page has the usual address.
    pub fn is_moved(&self) -> bool { self.moved.is_some() }

    /// The PDF that the website `target` publishes of its own pages, whose
    /// address is recorded.
    pub fn website_pdf(target: &NamedNode) -> NamedNode {
        identity("website-pdf", &[target.as_str()])
    }

    /// The copy of [`Self::website_pdf`] whose name has no version, so that
    /// links to it lead to the newest PDF.
    pub fn stable_website_pdf(target: &NamedNode) -> NamedNode {
        identity("stable-website-pdf", &[target.as_str()])
    }

    /// The address of `subject`, if the website placed it.
    pub async fn read(
        view: &RevisionView,
        subject: &NamedNode,
    ) -> Result<Option<Self>> {
        let Some(usual) = Self::literal(view, subject, "route").await? else {
            return Ok(None);
        };
        let moved = Self::literal(view, subject, "movedRoute").await?;
        Ok(Some(Self { usual, moved }))
    }

    async fn literal(
        view: &RevisionView,
        subject: &NamedNode,
        property: &str,
    ) -> Result<Option<String>> {
        match view.optional(subject, property).await? {
            Some(Term::Literal(value)) => Ok(Some(value.value().to_owned())),
            Some(_) => bail!("{subject} ga:{property} must be a literal"),
            None => Ok(None),
        }
    }

    /// The facts that record this address of `subject`.
    pub fn quads(&self, subject: &NamedNode) -> Vec<Quad> {
        // bounded: two facts.
        [
            ("route", Some(&self.usual)),
            ("movedRoute", self.moved.as_ref()),
        ]
        .into_iter()
        .filter_map(|(property, address)| {
            Some(Quad::new(
                subject.clone(),
                term(property),
                Literal::new_simple_literal(address?),
                GraphName::DefaultGraph,
            ))
        })
        .collect()
    }
}
