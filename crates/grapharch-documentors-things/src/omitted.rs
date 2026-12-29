//! The things whose pages an author turned off with `ga:omitOutput`.
use {
    super::{classes::Broader, thing::Thing},
    anyhow::Result,
    grapharch_core::{output::OutputKind, view::RevisionView},
    oxrdf::{NamedNode, Term},
    std::collections::HashSet,
};

/// What the project names with `ga:omitOutput`.
#[derive(Default)]
pub(crate) struct OmittedThings {
    all:   bool,
    // bounded: the statements of the author.
    named: HashSet<NamedNode>,
}

impl OmittedThings {
    pub(crate) async fn read(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Self> {
        let mut omitted = Self::default();
        let mut rows = view.objects(project, "omitOutput").await?;
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(named) = &row["value"] {
                omitted.all |= *named == OutputKind::things();
                omitted.named.insert(named.clone());
            }
        }
        Ok(omitted)
    }

    pub(crate) fn all(&self) -> bool { self.all }

    /// Whether an author named one of the IRIs of `thing`, or a class it is
    /// an instance of.
    pub(crate) fn holds(&self, thing: &Thing, broader: &Broader) -> bool {
        !self.named.is_empty() &&
            (thing.iris().any(|iri| self.named.contains(iri)) ||
                thing
                    .classes()
                    .flat_map(|class| broader.with(class))
                    .any(|class| self.named.contains(&class)))
    }
}
