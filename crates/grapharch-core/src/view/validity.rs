//! Whether the resources of a revision meet the constraints of their class.
use {
    super::RevisionView,
    crate::{
        definitions::Renderer,
        namespace::{RDF_TYPE, term},
        validation::{Field, TargetLayout, rules, unsigned},
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

/// The constraints of one GraphArch class.
pub struct ClassCheck {
    class:  &'static str,
    // bounded: the fixed vocabulary schema.
    fields: Vec<Field>,
}

impl ClassCheck {
    /// Those of every class that has constraints.
    pub fn all() -> impl Iterator<Item = Self> {
        rules().map(|(class, fields)| Self { class, fields })
    }

    /// The local name of the class.
    pub fn class(&self) -> &'static str { self.class }

    /// Fail when `subject` does not meet them in `view`. The project `known`
    /// may be declared later than the view.
    pub async fn require(
        &self,
        view: &RevisionView,
        subject: &NamedNode,
        known: Option<&NamedNode>,
    ) -> Result<()> {
        let mut layout = TargetLayout::new(subject);
        for field in &self.fields {
            let count = self.field(view, subject, field, known).await?;
            layout.observe(field, count);
        }
        match self.class {
            "Target" => Self::target(view, subject, &layout).await,
            "Scope" => Self::scope(view, subject).await,
            _ => Ok(()),
        }
    }

    /// Check the values of `field`, and return how many there are.
    async fn field(
        &self,
        view: &RevisionView,
        subject: &NamedNode,
        field: &Field,
        known: Option<&NamedNode>,
    ) -> Result<usize> {
        let mut rows = view.objects(subject, field.name).await?;
        let mut count = 0usize;
        while let Some(row) = rows.next().await? {
            count += 1;
            let value = &row["value"];
            if field.literal {
                field.check_literal(value, subject)?;
                continue;
            }
            let Term::NamedNode(node) = value else {
                bail!("{subject} {} must be an IRI", field.name)
            };
            field.check_iri(node)?;
            if let Some(reference) = field.reference {
                ensure!(
                    (reference == "Project" && known == Some(node)) ||
                        view.has_type(node, reference).await?,
                    "{subject} {} references undefined {reference}: {node}",
                    field.name
                );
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
        Ok(count)
    }

    async fn target(
        view: &RevisionView,
        subject: &NamedNode,
        layout: &TargetLayout<'_>,
    ) -> Result<()> {
        let renderer: Result<Renderer> = view.renderer(subject).await;
        let Ok(renderer) = renderer else {
            bail!("{subject} unsupported renderer")
        };
        layout.check(renderer)?;
        ensure!(
            !view.text(subject, "destination").await?.is_empty(),
            "{subject} empty destination"
        );
        Ok(())
    }

    async fn scope(view: &RevisionView, subject: &NamedNode) -> Result<()> {
        let depth = view.optional(subject, "maxDepth").await?;
        let mut traversals = view.objects(subject, "traverse").await?;
        ensure!(
            depth.is_some() || traversals.next().await?.is_none(),
            "{subject} traverse requires maxDepth"
        );
        if let Some(depth) = depth {
            unsigned(&depth, "scope maxDepth")?;
        }
        Ok(())
    }
}

impl RevisionView {
    /// Validate logical definitions using the same field contracts as
    /// standalone validation.
    pub async fn validate(&self) -> Result<()> {
        for check in ClassCheck::all() {
            let class = check.class();
            let pattern = self.pattern(
                &format!("?subject <{RDF_TYPE}> {}", term(class)),
                0,
            );
            let mut subjects = self
                .dataset()
                .select(format!(
                    "SELECT DISTINCT ?subject WHERE {{ {pattern} }}"
                ))
                .await?;
            while let Some(row) = subjects.next().await? {
                let Term::NamedNode(subject) = &row["subject"] else {
                    bail!("{class} requires a stable IRI")
                };
                check.require(self, subject, None).await?;
            }
        }
        Ok(())
    }
}
