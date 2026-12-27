//! Each classified reference as RDF, so links are queryable: backlinks, the
//! diagram index and the broken-link report.
use {
    super::{form::ReferenceForm, kind::Classification},
    crate::{
        dataset::identity,
        diagnostics::{Diagnostic, Severity},
        namespace::{RDF_TYPE, term},
    },
    anyhow::Result,
    oxrdf::{GraphName, Literal, NamedNode, Quad},
    std::{
        collections::HashSet,
        hash::{DefaultHasher, Hash, Hasher},
        sync::Mutex,
    },
};

/// Published file holding the reference records.
pub const FILE: &str = "references.nq";

/// The named graph of one target's reference records.
pub fn graph(target: &NamedNode) -> NamedNode {
    identity("references", &[target.as_str()])
}

/// One decided reference.
struct Recorded {
    source:   String,
    original: String,
    form:     &'static str,
    kind:     &'static str,
    target:   Option<String>,
    reason:   Option<String>,
}

/// A link that spells out an address of the website itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnSiteLink {
    /// The source of the page that has the link.
    pub source:   String,
    /// The link as written.
    pub original: String,
}

/// The distinct references kept and the number of links beyond them.
#[derive(Default)]
struct Records {
    // bounded: at most LINK_INDEX_ENTRIES references.
    entries: Vec<Recorded>,
    // bounded: one digest per entry.
    seen:    HashSet<u64>,
    omitted: usize,
}

/// The references decided while rendering one publication.
#[derive(Default)]
pub struct ReferenceRecorder {
    records:  Mutex<Records>,
    capacity: Option<usize>,
}

impl ReferenceRecorder {
    fn capacity(&self) -> usize {
        self.capacity
            .unwrap_or(crate::family_limits::LINK_INDEX_ENTRIES)
    }

    /// The quality issue of the links of `target` that have no record,
    /// which work like any other.
    pub fn omission(&self, target: &NamedNode) -> Result<Option<Diagnostic>> {
        let omitted = self
            .records
            .lock()
            .map_err(|_| anyhow::anyhow!("reference recorder"))?
            .omitted;
        Ok((omitted > 0).then(|| {
            Diagnostic::new(
                Severity::Warning,
                "references-not-recorded",
                format!(
                    "{omitted} links of the website are not recorded in \
                     {FILE}, because it holds at most {} references; the \
                     links themselves work",
                    self.capacity()
                ),
                target.as_str(),
            )
            .suggest(
                "Leave files whose subjects need no pages out with \
                 ga:excludeSourcePath or ga:excludeSourcePattern",
            )
        }))
    }

    /// Record a reference, or only count it when there is no room.
    pub fn record(
        &self,
        source: &str,
        original: &str,
        classification: &Classification,
    ) -> Result<()> {
        let mut hasher = DefaultHasher::new();
        (source, original).hash(&mut hasher);
        let digest = hasher.finish();
        let mut records = self
            .records
            .lock()
            .map_err(|_| anyhow::anyhow!("reference recorder"))?;
        if records.seen.contains(&digest) {
            return Ok(());
        }
        if records.entries.len() >= self.capacity() {
            records.omitted += 1;
            return Ok(());
        }
        records.seen.insert(digest);
        records.entries.push(Recorded {
            source:   source.to_owned(),
            original: original.to_owned(),
            form:     ReferenceForm::parse(original).term(),
            kind:     classification.kind.term(),
            target:   classification.href.clone(),
            reason:   match &classification.kind {
                super::ReferenceKind::Broken(reason) |
                super::ReferenceKind::OutOfScope(reason) |
                super::ReferenceKind::Undocumented(reason) => {
                    Some(reason.clone())
                },
                _ => None,
            },
        });
        Ok(())
    }

    /// The recorded links that spell out an address of the website.
    pub fn own_site_links(&self) -> Result<Vec<OwnSiteLink>> {
        let own = super::ReferenceKind::OwnSiteAbsolute.term();
        Ok(self
            .records
            .lock()
            .map_err(|_| anyhow::anyhow!("reference recorder"))?
            .entries
            .iter()
            .filter(|entry| entry.kind == own)
            .map(|entry| {
                OwnSiteLink {
                    source:   entry.source.clone(),
                    original: entry.original.clone(),
                }
            })
            .collect()) // bounded: the recorded references.
    }

    /// The records as N-Quads in `graph`, one `ga:Reference` per distinct
    /// source and original form.
    pub fn nquads(&self, graph: &NamedNode) -> Result<String> {
        let records = self
            .records
            .lock()
            .map_err(|_| anyhow::anyhow!("reference recorder"))?;
        let mut out = String::new();
        for entry in &records.entries {
            let node = identity("reference", &[&entry.source, &entry.original]);
            let mut put = |predicate: NamedNode, object: oxrdf::Term| {
                out.push_str(
                    &Quad::new(
                        node.clone(),
                        predicate,
                        object,
                        GraphName::NamedNode(graph.clone()),
                    )
                    .to_string(),
                );
                out.push_str(" .\n");
            };
            put(
                NamedNode::new_unchecked(RDF_TYPE),
                term("Reference").into(),
            );
            put(
                term("referenceSource"),
                Literal::new_simple_literal(&entry.source).into(),
            );
            put(
                term("originalReference"),
                Literal::new_simple_literal(&entry.original).into(),
            );
            put(term("referenceForm"), term(entry.form).into());
            put(term("referenceKind"), term(entry.kind).into());
            if let Some(target) = &entry.target {
                put(
                    term("referenceTarget"),
                    Literal::new_simple_literal(target).into(),
                );
            }
            if let Some(reason) = &entry.reason {
                put(
                    term("referenceReason"),
                    Literal::new_simple_literal(reason).into(),
                );
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::{Classification, NamedNode, ReferenceRecorder};

    #[test]
    fn links_beyond_the_record_are_counted_and_repeats_are_not() {
        let recorder =
            ReferenceRecorder { capacity: Some(2), ..Default::default() };
        let target = NamedNode::new_unchecked("urn:example:site");
        let link = Classification {
            kind: crate::reference::ReferenceKind::External,
            href: None,
        };
        for original in ["a", "b", "a"] {
            recorder.record("page", original, &link).unwrap();
        }
        assert!(recorder.omission(&target).unwrap().is_none());
        for original in ["c", "b", "d"] {
            recorder.record("page", original, &link).unwrap();
        }
        let issue = recorder.omission(&target).unwrap().unwrap();
        assert_eq!(issue.code, "references-not-recorded");
        assert!(
            issue.message.starts_with("2 links"),
            "{}",
            issue.message
        );
        let quads = recorder.nquads(&super::graph(&target)).unwrap();
        assert_eq!(quads.matches("originalReference").count(), 2);
    }
}
