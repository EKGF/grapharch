//! Typed, streaming access to the logical assertions of one pinned revision.
mod mistakes;
mod reading;
mod validity;
pub use validity::ClassCheck;
use {
    super::dataset::{CONTROL, Dataset, Rows},
    crate::{
        Mistake,
        namespace::{AT_LOCATION, RDF_TYPE, is_made_up, term},
    },
    anyhow::{Result, bail},
    oxrdf::{NamedNode, NamedNodeRef, Term},
};

/// A read-only view that cannot expose private or superseded contribution
/// graphs.
#[derive(Clone)]
pub struct RevisionView {
    dataset:  Dataset,
    revision: NamedNode,
}

impl RevisionView {
    pub fn dataset(&self) -> &Dataset { &self.dataset }

    /// The snapshot every read is bound to.
    pub(crate) fn revision(&self) -> &NamedNode { &self.revision }

    /// Bind all reads to one snapshot.
    pub fn new(dataset: Dataset, revision: NamedNode) -> Self {
        Self { dataset, revision }
    }

    /// Resolve the exact shared renderer definition selected by a target or
    /// plan.
    pub async fn renderer(
        &self,
        subject: &NamedNode,
    ) -> Result<crate::definitions::Renderer> {
        let renderer = self.node(subject, "renderer").await?;
        match crate::definitions::Renderer::of(subject, &renderer) {
            Ok(renderer) => Ok(renderer),
            Err(mistake) => self.refuse(mistake).await,
        }
    }

    /// Stream distinct values for a normalized publication predicate.
    pub async fn objects(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Result<Rows> {
        self.objects_by(subject, &term(property)).await
    }

    /// Stream values for a fully qualified RDF predicate, including standard
    /// metadata.
    pub async fn objects_by(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Rows> {
        self.dataset
            .values(&self.revision, subject, predicate)
            .await
    }

    /// Stream the distinct values of several fully qualified RDF predicates
    /// at once, as `?predicate` and `?value`.
    pub async fn properties(
        &self,
        subject: &NamedNode,
        predicates: Vec<NamedNode>, // bounded: named by the caller.
    ) -> Result<Rows> {
        self.dataset
            .properties(&self.revision, subject, predicates)
            .await
    }

    /// Whether any subject states `property` with this object.
    pub async fn is_object_of(
        &self,
        property: &str,
        object: &NamedNode,
    ) -> Result<bool> {
        self.dataset
            .states(
                &self.revision,
                None,
                term(property).as_ref(),
                object,
            )
            .await
    }

    /// Whether `subject` states `property` with this object.
    pub async fn relates(
        &self,
        subject: &NamedNode,
        property: &str,
        object: &NamedNode,
    ) -> Result<bool> {
        self.dataset
            .states(
                &self.revision,
                Some(subject),
                term(property).as_ref(),
                object,
            )
            .await
    }

    /// Stream at most `limit` distinct subjects stating `property` with
    /// `object`, in lexical order.
    pub async fn subjects(
        &self,
        property: &str,
        object: &Term,
        limit: usize,
    ) -> Result<Rows> {
        let pattern = self.pattern(
            &format!("?subject {} {object}", term(property)),
            0,
        );
        self.dataset
            .select(format!(
                "SELECT DISTINCT ?subject WHERE {{ {pattern} }} ORDER BY \
                 ?subject LIMIT {limit}"
            ))
            .await
    }

    /// Stream every logical statement about one subject, ordered by predicate
    /// and value. Callers bound how many statements they accept.
    pub async fn statements(&self, subject: &NamedNode) -> Result<Rows> {
        let pattern = self.pattern(&format!("{subject} ?predicate ?value"), 0);
        self.dataset
            .select(format!(
                "SELECT DISTINCT ?predicate ?value WHERE {{ {pattern} }} \
                 ORDER BY ?predicate ?value"
            ))
            .await
    }

    /// Read an optional singleton, rejecting ambiguity across contributions
    /// as [`Self::optional_by`] does.
    pub async fn optional(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Result<Option<Term>> {
        self.optional_by(subject, &term(property)).await
    }

    /// What to call `source` in a message: where it is, when its own name
    /// does not say so.
    pub async fn location_of(&self, source: &str) -> Result<String> {
        if is_made_up(source) &&
            let Some(Term::NamedNode(location)) = self
                .optional_by(
                    &NamedNode::new(source)?,
                    &NamedNode::new_unchecked(AT_LOCATION),
                )
                .await?
        {
            return Ok(location.into_string());
        }
        Ok(source.to_owned())
    }

    /// Read a required IRI reference.
    pub async fn node(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Result<NamedNode> {
        match self.optional(subject, property).await? {
            Some(Term::NamedNode(node)) => Ok(node),
            Some(value) => {
                self.refuse(Mistake::needs_identifier(
                    subject, property, &value,
                ))
                .await
            },
            None => self.refuse(Mistake::missing(subject, property)).await,
        }
    }

    /// Read a required literal without RDF serialization quotes.
    pub async fn text(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Result<String> {
        match self.optional(subject, property).await? {
            Some(Term::Literal(text)) => Ok(text.value().to_owned()),
            Some(value) => {
                self.refuse(Mistake::needs_text(subject, property, &value))
                    .await
            },
            None => self.refuse(Mistake::missing(subject, property)).await,
        }
    }

    /// The source that describes `subject`, the first by name when there are
    /// several.
    pub async fn described_in(
        &self,
        subject: &NamedNode,
    ) -> Result<Option<String>> {
        let pattern = self.pattern(&format!("{subject} ?predicate ?value"), 0);
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT ?origin WHERE {{ {pattern} GRAPH <{CONTROL}> {{ {} \
                 ?_attempt0 {} ?origin }} }} ORDER BY ?origin LIMIT 1",
                Dataset::logical_attempt(0),
                term("source")
            ))
            .await?;
        Ok(match rows.next().await? {
            Some(row) => {
                match &row["origin"] {
                    Term::Literal(origin) => Some(origin.value().to_owned()),
                    _ => bail!("a contribution without a source"),
                }
            },
            None => None,
        })
    }

    /// Determine whether an explicitly declared type exists in this revision.
    pub async fn has_type(
        &self,
        subject: &NamedNode,
        class: &str,
    ) -> Result<bool> {
        // bounded: at most the three processor classes.
        let classes = match class {
            "Processor" => {
                vec![
                    term("Processor"),
                    term("CollectorUse"),
                    term("DocumentorUse"),
                ]
            },
            "Authority" => {
                vec![NamedNode::new_unchecked(super::governance::AUTHORITY)]
            },
            _ => vec![term(class)],
        };
        for class in &classes {
            if self
                .dataset
                .states(
                    &self.revision,
                    Some(subject),
                    NamedNodeRef::new_unchecked(RDF_TYPE),
                    class,
                )
                .await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn pattern(&self, pattern: &str, index: u16) -> String {
        Dataset::logical_pattern(&self.revision, pattern, index)
    }

    /// Bind `?file{index}` to the file that the statement of the
    /// [`Self::pattern`] with the same index was collected from. A statement
    /// that was not read from a file has no match.
    pub fn file_pattern(&self, index: u16) -> String {
        format!(
            "GRAPH <{CONTROL}> {{ {} ?_stated{index} {} ?_attempt{index} . \
             ?_contribution{index} {} ?file{index} }} FILTER EXISTS {{ GRAPH \
             {} {{ ?_contribution{index} {} ?_stated{index} }} }}",
            Dataset::logical_attempt(index),
            term("data"),
            term("describesFile"),
            self.revision,
            term("head")
        )
    }

    /// Match `pattern` in a revision of only a few contributions, such as
    /// one source file; see [`Dataset::contribution_pattern`].
    pub fn contribution_pattern(&self, pattern: &str, index: u16) -> String {
        Dataset::contribution_pattern(&self.revision, pattern, index)
    }
}
