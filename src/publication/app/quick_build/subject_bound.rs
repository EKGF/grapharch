//! An opt-in bound on the named typed subjects the quick reference
//! documents. There is no default: a vocabulary of any size is documented.
//! A bound set with `ga:maxReferenceSubjects` on a site overlay, or with
//! `--max-subjects`, documents subjects in source path order up to the bound
//! and reports the rest as one quality issue that counts them.
use {
    crate::publication::core::{
        diagnostics::{Diagnostic, Severity},
        view::RevisionView,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::num::NonZeroUsize,
};

/// The overlay property that sets the bound.
pub(super) const SETTING: &str = "maxReferenceSubjects";
/// The quality issue code of subjects beyond the bound.
pub(super) const OMITTED: &str = "reference-subjects-omitted";

/// How many named typed subjects the quick reference documents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SubjectBound {
    /// Every subject.
    #[default]
    Unbounded,
    /// At most this many, in source path order.
    AtMost(NonZeroUsize),
}

impl SubjectBound {
    /// A bound of `value` subjects, which must be at least one.
    pub(crate) fn try_new(value: u64) -> Result<Self> {
        let value = usize::try_from(value)
            .ok()
            .and_then(NonZeroUsize::new)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "the reference subject bound must be a positive integer, \
                     not {value}"
                )
            })?;
        Ok(Self::AtMost(value))
    }

    /// The bound an overlay declares with `ga:maxReferenceSubjects`.
    pub(super) async fn read(
        view: &RevisionView,
        overlay: &NamedNode,
    ) -> Result<Self> {
        match view.optional(overlay, SETTING).await? {
            None => Ok(Self::Unbounded),
            Some(Term::Literal(value)) => {
                let parsed = value.value().parse::<u64>().map_err(|_| {
                    anyhow::anyhow!(
                        "overlay {overlay} ga:{SETTING} must be a positive \
                         integer, not {}",
                        value.value()
                    )
                })?;
                ensure!(
                    parsed > 0,
                    "overlay {overlay} ga:{SETTING} must be a positive integer"
                );
                Self::try_new(parsed)
            },
            Some(other) => {
                bail!(
                    "overlay {overlay} ga:{SETTING} must be an integer \
                     literal, not {other}"
                )
            },
        }
    }

    /// This bound, unless `explicit` (the command line) sets one.
    pub(crate) fn overridden_by(self, explicit: Self) -> Self {
        match explicit {
            Self::Unbounded => self,
            bound @ Self::AtMost(_) => bound,
        }
    }

    /// Whether one more subject is documented after `documented` subjects.
    pub(super) fn admits(self, documented: usize) -> bool {
        match self {
            Self::Unbounded => true,
            Self::AtMost(bound) => documented < bound.get(),
        }
    }

    /// The quality issue for `omitted` subjects beyond the bound, about
    /// `reference`.
    pub(super) fn omission(
        self,
        omitted: usize,
        reference: &NamedNode,
    ) -> Option<Diagnostic> {
        let Self::AtMost(bound) = self else {
            return None
        };
        (omitted > 0).then(|| {
            Diagnostic::new(
                Severity::Warning,
                OMITTED,
                format!(
                    "The quick reference documents {bound} named typed \
                     subjects, the configured bound; {omitted} more are \
                     omitted."
                ),
                reference.as_str(),
            )
            .suggest(format!(
                "Raise ga:{SETTING} (or --max-subjects), remove it to \
                 document every subject, or exclude files with \
                 ga:excludeSourcePath or ga:excludeSourcePattern."
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::SubjectBound;

    #[test]
    fn a_bound_admits_subjects_up_to_its_value_and_reports_the_rest() {
        let bound = SubjectBound::try_new(2).unwrap();
        assert!(bound.admits(1));
        assert!(!bound.admits(2));
        assert!(SubjectBound::Unbounded.admits(usize::MAX - 1));
        assert!(SubjectBound::try_new(0).is_err());
        let project = oxrdf::NamedNode::new_unchecked("urn:example:project");
        assert!(bound.omission(0, &project).is_none());
        let issue = bound.omission(3, &project).unwrap();
        assert_eq!(issue.code, super::OMITTED);
        assert!(
            issue.message.contains("3 more"),
            "{}",
            issue.message
        );
        assert!(SubjectBound::Unbounded.omission(3, &project).is_none());
        assert_eq!(
            SubjectBound::Unbounded.overridden_by(bound),
            bound
        );
        assert_eq!(
            bound.overridden_by(SubjectBound::Unbounded),
            bound
        );
    }
}
