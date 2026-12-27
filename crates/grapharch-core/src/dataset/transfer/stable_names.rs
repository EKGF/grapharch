//! Names of contributions that do not depend on the build.
//!
//! In a store every attempt to contribute has a random name, so that two
//! attempts never write into each other's graphs. An export is published,
//! and the same content must give the same file. There an attempt is named
//! after the version that it is the data of, and its graphs after it. The
//! records of a publishing job get the name under which it is published.
mod jobs;

use {
    self::jobs::JobNames,
    super::super::{CONTROL, backend::BackendStore, identity},
    crate::namespace::term,
    oxrdf::{GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term},
    std::{
        collections::{BTreeMap, BTreeSet},
        io,
    },
};

/// The start of the revision of an attempt that has not read its source.
const PENDING: &str = "pending:";

/// The published names of the randomly named resources of one store.
#[derive(Default)]
pub(super) struct StableNames {
    // bounded: the attempts of one build and their graphs, some for each
    // source file.
    contributions: BTreeMap<NamedNode, NamedNode>,
    jobs:          JobNames,
}

impl StableNames {
    pub(super) fn of(store: &BackendStore) -> io::Result<Self> {
        let mut names = Self { jobs: JobNames::of(store)?, ..Self::default() };
        let mut published = BTreeSet::new(); // bounded: as `names`.
        for quad in Self::stated(store, "data") {
            if let Term::NamedNode(attempt) = quad?.object {
                published.insert(attempt);
            }
        }
        for quad in Self::stated(store, "version") {
            let (attempt, version) = Self::link(quad?)?;
            let name = if published.contains(&attempt) {
                identity("attempt", &[version.as_str()])
            } else {
                names.unpublished(store, &attempt, &version)?
            };
            names.contributions.insert(attempt, name);
        }
        for quad in Self::stated(store, "attempt") {
            let (graph, attempt) = Self::link(quad?)?;
            let Some(attempt) = names.contributions.get(&attempt).cloned()
            else {
                continue;
            };
            let mut originals = store.quads_for_pattern(
                Some(graph.as_ref().into()),
                Some(term("original").as_ref()),
                None,
                Some(NamedNode::new_unchecked(CONTROL).as_ref().into()),
            );
            if let Some(quad) = originals.next().transpose()? &&
                let Term::Literal(original) = quad.object
            {
                let name =
                    identity("graph", &[attempt.as_str(), original.value()]);
                names.contributions.insert(graph, name);
            }
        }
        Ok(names)
    }

    /// The name of an attempt that failed. A version that it never read is
    /// random too, and is named after the contribution.
    fn unpublished(
        &mut self,
        store: &BackendStore,
        attempt: &NamedNode,
        version: &NamedNode,
    ) -> io::Result<NamedNode> {
        let mut described = Vec::new(); // bounded: three values.
        let mut pending = false;
        for property in ["project", "collector", "source", "stage"] {
            for quad in Self::about(store, attempt, property) {
                described.push(match quad?.object {
                    Term::NamedNode(node) => node.into_string(),
                    Term::Literal(literal) => literal.value().to_owned(),
                    other => other.to_string(),
                });
            }
        }
        for quad in Self::about(store, attempt, "revision") {
            pending |= matches!(quad?.object, Term::Literal(revision)
                if revision.value().starts_with(PENDING));
        }
        let version = if pending {
            let parts: Vec<&str> =
                described.iter().map(String::as_str).collect(); // bounded: as above.
            let name = identity("unread-version", &parts);
            self.contributions.insert(version.clone(), name.clone());
            name
        } else {
            version.clone()
        };
        Ok(identity("failed-attempt", &[version.as_str()]))
    }

    /// `quad` with the published names.
    pub(super) fn rename(&self, mut quad: Quad) -> Quad {
        if let NamedOrBlankNode::NamedNode(subject) = &mut quad.subject {
            self.replace(subject);
        }
        match &mut quad.object {
            Term::NamedNode(object) => self.replace(object),
            Term::Literal(literal)
                if quad.predicate == term("revision") &&
                    literal.value().starts_with(PENDING) =>
            {
                *literal = Literal::new_simple_literal("pending");
            },
            Term::Literal(literal) if quad.predicate == term("revision") => {
                if let Some(name) = self.jobs.name(literal.value()) {
                    *literal = Literal::new_simple_literal(name);
                }
            },
            _ => {},
        }
        if let GraphName::NamedNode(graph) = &mut quad.graph_name {
            self.replace(graph);
        }
        quad
    }

    fn replace(&self, node: &mut NamedNode) {
        if let Some(name) = self.contributions.get(node) {
            node.clone_from(name);
        } else if let Some(name) = self.jobs.rename(node) {
            *node = name;
        }
    }

    fn link(quad: Quad) -> io::Result<(NamedNode, NamedNode)> {
        match (quad.subject, quad.object) {
            (NamedOrBlankNode::NamedNode(s), Term::NamedNode(o)) => Ok((s, o)),
            _ => {
                Err(io::Error::other(
                    "a contribution must have an IRI",
                ))
            },
        }
    }

    fn stated<'a>(
        store: &'a BackendStore,
        property: &str,
    ) -> impl Iterator<Item = io::Result<Quad>> + use<'a> {
        store.quads_for_pattern(
            None,
            Some(term(property).as_ref()),
            None,
            Some(NamedNode::new_unchecked(CONTROL).as_ref().into()),
        )
    }

    fn about<'a>(
        store: &'a BackendStore,
        attempt: &NamedNode,
        property: &str,
    ) -> impl Iterator<Item = io::Result<Quad>> + use<'a> {
        store.quads_for_pattern(
            Some(attempt.as_ref().into()),
            Some(term(property).as_ref()),
            None,
            Some(NamedNode::new_unchecked(CONTROL).as_ref().into()),
        )
    }
}

#[cfg(test)]
mod tests {
    use {super::*, crate::dataset::Dataset, anyhow::Result};

    /// The export of a dataset with a contribution, one that is replaced and
    /// one that fails.
    async fn exported() -> Result<String> {
        let dataset = Dataset::memory()?;
        let quad = |object: &str| {
            Quad::new(
                NamedNode::new_unchecked("urn:s"),
                NamedNode::new_unchecked("urn:p"),
                Literal::new_simple_literal(object),
                NamedNode::new_unchecked("urn:g"),
            )
        };
        for revision in ["one", "two"] {
            let attempt = dataset
                .begin("urn:project", "urn:collector", "a.ttl", revision)
                .await?;
            attempt.push(vec![quad(revision)]).await?;
            attempt.complete().await?;
        }
        let pending = format!("{PENDING}{}", uuid::Uuid::new_v4());
        let failed = dataset
            .begin("urn:project", "urn:collector", "b.ttl", &pending)
            .await?;
        failed.push(vec![quad("lost")]).await?;
        failed.abort().await?;
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("graph.nq");
        dataset.export(file.clone()).await?;
        // What is read back is the same dataset under the published names.
        let restored = Dataset::memory()?;
        restored.import(file.clone()).await?;
        assert_eq!(
            restored.snapshot().await?,
            dataset.snapshot().await?
        );
        Ok(std::fs::read_to_string(file)?)
    }

    #[tokio::test]
    async fn the_same_content_gives_the_same_file() -> Result<()> {
        let first = exported().await?;
        assert_eq!(first, exported().await?);
        assert!(first.contains("\"two\""), "{first}");
        assert!(first.lines().is_sorted(), "{first}");
        Ok(())
    }
}
