//! Resources of one source that are no GraphArch resources after all: they
//! are incomplete or wrong, so the source is collected without the statements
//! that give them their GraphArch class.
use {
    anyhow::Result,
    grapharch_core::{
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        namespace::RDF_TYPE,
        writer::ContributionStream,
    },
    oxrdf::{NamedNode, NamedOrBlankNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::collections::{BTreeMap, BTreeSet},
};

/// Stable diagnostic code of such a resource.
pub const UNUSABLE_RESOURCE: &str = "unusable-grapharch-resource";

/// Why a resource is not used as one of a class.
#[derive(Clone, Debug)]
struct Unusable {
    /// The classes the source states of it that make it one.
    // bounded: the types of one resource in one source.
    types: BTreeSet<NamedNode>,
    reason: String,
}

/// The resources to leave out of one source, each with the GraphArch class it
/// is not used as.
#[derive(Clone, Debug, Default)]
pub struct UnusableResources(
    // bounded: resources of one size-limited source.
    BTreeMap<(NamedNode, &'static str), Unusable>,
);

impl UnusableResources {
    /// Leave out that `subject` has the class `stated`, which makes it a
    /// resource of the GraphArch class `class`.
    pub fn leave_out(
        &mut self,
        subject: &NamedNode,
        stated: &NamedNode,
        class: &'static str,
        reason: &str,
    ) {
        self.0
            .entry((subject.clone(), class))
            .or_insert_with(|| {
                Unusable {
                    types:  BTreeSet::new(),
                    reason: reason
                        .strip_prefix(&format!("{subject} "))
                        .unwrap_or(reason)
                        .to_owned(),
                }
            })
            .types
            .insert(stated.clone());
    }

    /// Whether `quad` is one of the statements to leave out.
    pub(crate) fn contains(&self, quad: &Quad) -> bool {
        let (NamedOrBlankNode::NamedNode(subject), Term::NamedNode(stated)) =
            (&quad.subject, &quad.object)
        else {
            return false;
        };
        !self.0.is_empty() &&
            quad.predicate.as_str() == RDF_TYPE &&
            self.0.iter().any(|((unusable, _), left_out)| {
                unusable == subject && left_out.types.contains(stated)
            })
    }

    /// The revision of a source at `revision` without them.
    pub fn revision(&self, revision: String) -> String {
        if self.0.is_empty() {
            return revision;
        }
        let mut digest = Sha256::new();
        for ((subject, class), left_out) in &self.0 {
            digest.update(format!("{subject} {class}"));
            for stated in &left_out.types {
                digest.update(format!(" {stated}"));
            }
            digest.update(format!(" {}\n", left_out.reason));
        }
        format!(
            "{revision}:without:{}",
            hex::encode(digest.finalize())
        )
    }

    /// Report each of them in the contribution that `observer` makes.
    pub(crate) async fn report(
        &self,
        observer: &Observer<'_>,
        file: &str,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        for ((subject, class), left_out) in &self.0 {
            observer
                .contribute(
                    stream,
                    &NamedNode::new(observer.project)?,
                    Diagnostic::new(
                        Severity::Warning,
                        UNUSABLE_RESOURCE,
                        format!(
                            "{subject} is not used as a ga:{class}: {}",
                            left_out.reason
                        ),
                        subject.as_str(),
                    )
                    .at(SourceLocation::file(file))
                    .suggest(
                        "Correct or complete the resource, or give it a class \
                         of your own that is no subclass of a GraphArch class",
                    ),
                )
                .await?;
        }
        Ok(())
    }
}
