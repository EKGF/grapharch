//! The published names of publishing jobs.
use {
    super::super::super::backend::BackendStore,
    oxrdf::{NamedNode, NamedNodeRef, NamedOrBlankNode, Quad, Term},
    std::{collections::BTreeMap, io},
};

const PUBLICATIONS: NamedNodeRef<'static> =
    NamedNodeRef::new_unchecked("urn:grapharch:publications");
const IDENTIFIER: NamedNodeRef<'static> =
    NamedNodeRef::new_unchecked("http://purl.org/dc/terms/identifier");
const PREFIX: &str = "urn:grapharch:";
const PUBLICATION: &str = "urn:grapharch:publication:";

/// The published name of each job, by its random one.
#[derive(Default)]
pub(super) struct JobNames(
    // bounded: the targets that one build publishes.
    BTreeMap<String, String>,
);

impl JobNames {
    pub(super) fn of(store: &BackendStore) -> io::Result<Self> {
        // The jobs of each published name, by what the store states about
        // them.
        // bounded: as the names.
        let mut jobs: BTreeMap<String, Vec<(Vec<String>, String)>> =
            BTreeMap::new();
        for quad in store.quads_for_pattern(
            None,
            Some(IDENTIFIER),
            None,
            Some(PUBLICATIONS.into()),
        ) {
            let quad = quad?;
            if let NamedOrBlankNode::NamedNode(subject) = &quad.subject &&
                let Some(job) = subject.as_str().strip_prefix(PUBLICATION) &&
                let Term::Literal(name) = &quad.object
            {
                jobs.entry(name.value().to_owned())
                    .or_default()
                    .push((Self::described(store, subject, job)?, job.into()));
            }
        }
        let mut names = BTreeMap::new();
        for (name, mut jobs) in jobs {
            // A preview can publish the same content more than once.
            jobs.sort();
            for (index, (_, job)) in jobs.into_iter().enumerate() {
                names.insert(job, match index {
                    0 => name.clone(),
                    _ => format!("{name}-{}", index + 1),
                });
            }
        }
        Ok(Self(names))
    }

    /// What the store states about `job`, without its name, in a fixed order.
    fn described(
        store: &BackendStore,
        subject: &NamedNode,
        job: &str,
    ) -> io::Result<Vec<String>> {
        let mut described = store
            .quads_for_pattern(
                Some(subject.as_ref().into()),
                None,
                None,
                Some(PUBLICATIONS.into()),
            )
            .map(|quad: io::Result<Quad>| {
                quad.map(|quad| {
                    format!("{} {}", quad.predicate, quad.object)
                        .replace(job, "")
                })
            })
            // bounded: fixed facts and the issue budget of one publication.
            .collect::<io::Result<Vec<_>>>()?;
        described.sort_unstable();
        Ok(described)
    }

    /// The published name of `job`.
    pub(super) fn name(&self, job: &str) -> Option<&str> {
        self.0.get(job).map(String::as_str)
    }

    /// The published name of `node`, when it is named after a job, as in
    /// `urn:grapharch:quality-result:<job>:0`.
    pub(super) fn rename(&self, node: &NamedNode) -> Option<NamedNode> {
        let (kind, rest) =
            node.as_str().strip_prefix(PREFIX)?.split_once(':')?;
        let (job, part) = match rest.split_once(':') {
            Some((job, part)) => (job, Some(part)),
            None => (rest, None),
        };
        let name = self.name(job)?;
        Some(NamedNode::new_unchecked(match part {
            Some(part) => format!("{PREFIX}{kind}:{name}:{part}"),
            None => format!("{PREFIX}{kind}:{name}"),
        }))
    }
}
