//! Whether the resources of a revision meet the constraints of their class.
use {
    super::RevisionView,
    crate::{
        Mistake,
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

    /// Fail with a [`Mistake`] when `subject` does not meet them in `view`. The
    /// project `known` may be declared later than the view.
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
            "Target" => {
                let renderer = view.node(subject, "renderer").await?;
                Ok(layout.check(Renderer::of(subject, &renderer)?)?)
            },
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
        let mut values = Vec::new(); // bounded: what files state of one subject.
        let mut count = 0usize;
        while let Some(row) = rows.next().await? {
            count += 1;
            let value = &row["value"];
            if !field.multiple {
                values.push(value.clone());
            }
            if field.literal {
                field.check_literal(value, subject)?;
                continue;
            }
            let Term::NamedNode(node) = value else {
                bail!(Mistake::needs_identifier(
                    subject, field.name, value
                ))
            };
            field.check_iri(node, subject)?;
            if let Some(reference) = field.reference {
                ensure!(
                    (reference == "Project" && known == Some(node)) ||
                        view.has_type(node, reference).await?,
                    Mistake::undescribed(subject, field.name, node, reference)
                );
            }
        }
        ensure!(
            !field.required || count > 0,
            Mistake::missing(subject, field.name)
        );
        ensure!(
            values.len() <= 1,
            Mistake::several(subject, &term(field.name), values)
        );
        Ok(count)
    }

    async fn scope(view: &RevisionView, subject: &NamedNode) -> Result<()> {
        let mut depths = view.objects(subject, "maxDepth").await?;
        let mut found = Vec::new(); // bounded: what files state of one scope.
        while let Some(row) = depths.next().await? {
            found.push(row["value"].clone());
        }
        drop(depths);
        ensure!(
            found.len() <= 1,
            Mistake::several(subject, &term("maxDepth"), found)
        );
        let mut traversals = view.objects(subject, "traverse").await?;
        let Some(depth) = found.first() else {
            ensure!(
                traversals.next().await?.is_none(),
                Mistake::missing(subject, "maxDepth").at("traverse")
            );
            return Ok(());
        };
        ensure!(
            unsigned(depth, "maxDepth").is_ok(),
            Mistake::is_not(subject, "maxDepth", depth, "a whole number")
        );
        Ok(())
    }
}

impl RevisionView {
    /// Check every resource of the configuration. A mistake is reported with
    /// its file and line.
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
                if let Err(error) = check.require(self, subject, None).await {
                    return Err(self.placed(error).await);
                }
            }
        }
        Ok(())
    }
}
