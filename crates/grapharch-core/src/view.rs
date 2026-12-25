//! Typed, streaming access to the logical assertions of one pinned revision.

use {
    super::{
        dataset::{Dataset, Rows},
        validation::rules,
    },
    crate::namespace::{RDF_TYPE, term},
    anyhow::{Result, bail, ensure},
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
        crate::definitions::Renderer::from_node(
            &self.node(subject, "renderer").await?,
        )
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

    /// Read an optional singleton, rejecting ambiguity across contributions.
    pub async fn optional(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Result<Option<Term>> {
        self.optional_by(subject, &term(property)).await
    }

    /// Read an optional singleton for a fully qualified RDF predicate.
    pub async fn optional_by(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Option<Term>> {
        let mut rows = self.objects_by(subject, predicate).await?;
        let value = rows.next().await?.map(|row| row["value"].clone());
        ensure!(
            rows.next().await?.is_none(),
            "{subject} conflicting {predicate}"
        );
        Ok(value)
    }

    /// Read a required IRI reference.
    pub async fn node(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Result<NamedNode> {
        match self.optional(subject, property).await? {
            Some(Term::NamedNode(node)) => Ok(node),
            _ => bail!("{subject} missing or invalid {property} IRI"),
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
            _ => bail!("{subject} missing or invalid {property} literal"),
        }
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

    /// Validate logical definitions using the same field contracts as
    /// standalone validation.
    pub async fn validate(&self) -> Result<()> {
        for (class, fields) in rules() {
            let pattern = self.pattern(
                &format!("?subject <{RDF_TYPE}> {}", term(class)),
                0,
            );
            let mut subjects = self
                .dataset
                .select(format!(
                    "SELECT DISTINCT ?subject WHERE {{ {pattern} }}"
                ))
                .await?;
            while let Some(row) = subjects.next().await? {
                let Term::NamedNode(subject) = &row["subject"] else {
                    bail!("{class} requires a stable IRI")
                };
                let mut layout = super::validation::TargetLayout::new(subject);
                for field in &fields {
                    let mut rows = self.objects(subject, field.name).await?;
                    let mut count = 0usize;
                    while let Some(row) = rows.next().await? {
                        count += 1;
                        let value = &row["value"];
                        if field.literal {
                            field.check_literal(value, subject)?;
                        } else {
                            let Term::NamedNode(node) = value else {
                                bail!("{subject} {} must be an IRI", field.name)
                            };
                            field.check_iri(node)?;
                            if let Some(reference) = field.reference {
                                ensure!(
                                    self.has_type(node, reference).await?,
                                    "{subject} {} references undefined \
                                     {reference}: {node}",
                                    field.name
                                );
                            }
                        }
                    }
                    ensure!(
                        !field.required || count > 0,
                        "{subject} missing {}",
                        field.name
                    );
                    ensure!(
                        field.multiple || count <= 1,
                        "{subject} conflicting {}",
                        field.name
                    );
                    layout.observe(field, count);
                }
                if class == "Target" {
                    let Ok(renderer) = self.renderer(subject).await else {
                        bail!("{subject} unsupported renderer")
                    };
                    layout.check(renderer)?;
                    ensure!(
                        !self.text(subject, "destination").await?.is_empty(),
                        "{subject} empty destination"
                    );
                }
                if class == "Scope" {
                    let depth = self.optional(subject, "maxDepth").await?;
                    let mut traversals =
                        self.objects(subject, "traverse").await?;
                    ensure!(
                        depth.is_some() || traversals.next().await?.is_none(),
                        "{subject} traverse requires maxDepth"
                    );
                    if let Some(depth) = depth {
                        super::validation::unsigned(&depth, "scope maxDepth")?;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn pattern(&self, pattern: &str, index: u16) -> String {
        Dataset::logical_pattern(&self.revision, pattern, index)
    }

    /// Match `pattern` in a revision of only a few contributions, such as
    /// one source file; see [`Dataset::contribution_pattern`].
    pub fn contribution_pattern(&self, pattern: &str, index: u16) -> String {
        Dataset::contribution_pattern(&self.revision, pattern, index)
    }
}
