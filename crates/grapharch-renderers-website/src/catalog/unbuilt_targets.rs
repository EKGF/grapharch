//! The specifications that belong to this website and are not in it, because
//! they could not be built. A link to one is broken for that reason, and not
//! because its author named a file that does not exist.
use {
    super::{Catalog, Plan},
    anyhow::Result,
    oxrdf::{NamedNode, Term},
    url::Url,
};

/// Where each missing specification would be, below the website's root.
#[derive(Debug, Default)]
pub(crate) struct UnbuiltTargets(Vec<UnbuiltTarget>); // bounded: the project's targets.

#[derive(Debug)]
struct UnbuiltTarget {
    iri:   NamedNode,
    /// Its directory, with a slash at the end.
    place: String,
}

impl UnbuiltTargets {
    /// The specifications of the project that the website generates and that
    /// published no entry page.
    pub(super) async fn read(plan: &Plan, catalog: &Catalog) -> Result<Self> {
        let mut unbuilt = Vec::new(); // bounded: the project's targets.
        let mut targets = plan.source.objects(&plan.project, "target").await?;
        while let Some(row) = targets.next().await? {
            let Term::NamedNode(iri) = &row["value"] else {
                anyhow::bail!("publication target must be an IRI")
            };
            if plan.source.optional(iri, "ontologySource").await?.is_none() {
                continue;
            }
            let destination = plan.source.text(iri, "destination").await?;
            let place = format!("{destination}/");
            if !catalog.routes.contains_key(&format!("{place}index.html")) {
                unbuilt.push(UnbuiltTarget { iri: iri.clone(), place });
            }
        }
        Ok(Self(unbuilt))
    }

    /// The target that `link`, as written in `source`, leads to.
    pub(crate) fn reached(
        &self,
        source: &str,
        link: &str,
    ) -> Option<&NamedNode> {
        if self.0.is_empty() {
            return None;
        }
        let page =
            Url::parse(&format!("https://grapharch.invalid/{source}")).ok()?;
        let reached = page.join(link).ok()?;
        if reached.host_str() != page.host_str() {
            return None;
        }
        self.at(reached.path().trim_start_matches('/'))
    }

    /// The target that has the address `path`, below the website's root.
    pub(crate) fn at(&self, path: &str) -> Option<&NamedNode> {
        self.0
            .iter()
            .find(|target| {
                path.starts_with(&target.place) ||
                    target.place.strip_suffix('/') == Some(path)
            })
            .map(|target| &target.iri)
    }
}
