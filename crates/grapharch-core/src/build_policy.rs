//! What a content or source error does to a build.
//!
//! GraphArch mostly runs in CI, where a site to look at is wanted with or
//! without problems. Every content or source error is therefore a typed
//! quality issue: the affected item is skipped or rendered with a fallback,
//! and the website, PDFs and quality-issues report are always produced. The
//! policy decides only what an issue does to the run:
//!
//! - [`BuildPolicy::Lenient`] (the default) reports it and exits successfully;
//! - [`BuildPolicy::Strict`] runs the full build, then fails when an issue is
//!   at or above its severity threshold;
//! - [`BuildPolicy::FailFast`] stops at the first issue that is at least a
//!   warning. Informational review findings never stop a build.
//!
//! Failures where no meaningful output is possible (an unwritable output, an
//! unparseable top-level configuration, a missing external tool for a
//! requested output, internal invariant violations) are ordinary errors in
//! every mode; they never become issues.
use {
    super::diagnostics::{Diagnostic, Grouped, Severity},
    anyhow::{Result, bail},
    serde::{Deserialize, Deserializer, Serialize, Serializer},
    std::{fmt, str::FromStr},
};

/// What a content or source error does to a build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuildPolicy {
    /// Report every issue and exit successfully.
    #[default]
    Lenient,
    /// Complete the build, then fail when an issue reaches `threshold`.
    Strict {
        /// The least severe issue that fails the build.
        threshold: Severity,
    },
    /// Stop at the first issue that is at least a warning.
    FailFast,
}

/// The outcome a completed build's issues give under a policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// No issue was reported.
    Clean,
    /// Issues were reported; none fails the build.
    Reported {
        /// Number of issues, also those the report only counts.
        issues: usize,
        /// Number of issues the report lists.
        listed: usize,
    },
    /// Issues at or above the strict threshold fail the build.
    Failed {
        /// Number of issues, also those the report only counts.
        issues:    usize,
        /// Number of issues the report lists.
        listed:    usize,
        /// Number of issues at or above `threshold`.
        failing:   usize,
        /// The strict threshold.
        threshold: Severity,
    },
}

impl BuildPolicy {
    /// The policy that `--strict[=SEVERITY]` and `--fail-fast` select.
    pub fn from_flags(strict: Option<Severity>, fail_fast: bool) -> Self {
        match (strict, fail_fast) {
            (_, true) => Self::FailFast,
            (Some(threshold), false) => Self::Strict { threshold },
            (None, false) => Self::Lenient,
        }
    }

    /// Decide what one issue does now: under fail-fast a warning or error is
    /// the build's error; otherwise the issue is kept for the report.
    pub fn admit(self, issue: Diagnostic) -> Result<Diagnostic> {
        if self.stops_at(&issue) {
            bail!(issue.failure())
        }
        Ok(issue)
    }

    fn stops_at(self, issue: &Diagnostic) -> bool {
        self == Self::FailFast && issue.severity >= Severity::Warning
    }

    /// Decide whether issues already found before an operation stop it; under
    /// fail-fast the first one does.
    pub fn admit_all<'a>(
        self,
        issues: impl IntoIterator<Item = &'a Diagnostic>,
    ) -> Result<()> {
        match issues.into_iter().find(|issue| self.stops_at(issue)) {
            Some(first) => bail!(first.failure()),
            None => Ok(()),
        }
    }

    /// The least severity that fails a complete build.
    pub fn threshold(self) -> Option<Severity> {
        match self {
            Self::Strict { threshold } => Some(threshold),
            Self::Lenient | Self::FailFast => None,
        }
    }

    /// The outcome of a completed build that reported `issues`.
    pub fn verdict<'a>(
        self,
        issues: impl IntoIterator<Item = &'a Diagnostic>,
    ) -> Verdict {
        let mut listed = 0;
        let mut count = 0;
        let mut failing = 0;
        let mut add = |severity: Severity, number: usize| {
            count += number;
            if self.threshold().is_some_and(|least| severity >= least) {
                failing += number;
            }
        };
        for issue in issues {
            if issue.is_summary() {
                for unlisted in &issue.unlisted {
                    add(unlisted.severity, unlisted.count);
                }
            } else {
                listed += 1;
                add(issue.severity, 1);
            }
        }
        match self {
            Self::Strict { threshold } if failing > 0 => {
                Verdict::Failed { issues: count, listed, failing, threshold }
            },
            _ if count == 0 => Verdict::Clean,
            _ => Verdict::Reported { issues: count, listed },
        }
    }
}

impl Verdict {
    /// The one-line summary printed after a build.
    pub fn summary(self, report: Option<&std::path::Path>) -> String {
        let place = report.map_or_else(String::new, |path| {
            format!("; see {}", path.display())
        });
        let total = |issues: usize, listed: usize| {
            let cut = if listed < issues {
                format!(
                    ", {} of them listed in the report",
                    Grouped(listed)
                )
            } else {
                String::new()
            };
            format!("{} quality issue(s){cut}", Grouped(issues))
        };
        match self {
            Self::Clean => "No quality issues".to_owned(),
            Self::Reported { issues, listed } => {
                format!("{}{place}", total(issues, listed))
            },
            Self::Failed { issues, listed, failing, threshold } => {
                format!(
                    "{}, {} at or above {threshold}{place}",
                    total(issues, listed),
                    Grouped(failing)
                )
            },
        }
    }

    /// Fail a build whose issues reach the strict threshold.
    pub fn ensure_passed(self) -> Result<()> {
        if let Self::Failed { failing, threshold, .. } = self {
            bail!(
                "strict build failed: {} quality issue(s) at or above \
                 {threshold}",
                Grouped(failing)
            )
        }
        Ok(())
    }
}

/// The issues a renderer finds, reported under one build policy. Shared by
/// concurrent page renderers; bounded like every publication's diagnostics.
#[derive(Debug, Default)]
pub struct IssueLedger {
    policy:     BuildPolicy,
    severities: super::issue_severity::SeverityOverrides,
    issues:     std::sync::Mutex<Reported>,
}

/// Most reported issues one ledger recognizes when they are found again: as
/// many as a publication has links. Beyond it a repeat is counted again.
const RECOGNIZED: usize = crate::family_limits::LINK_INDEX_ENTRIES;

/// The issues to list, the number of the others, and which were reported.
#[derive(Debug, Default)]
struct Reported {
    shortlist: super::issue_budget::IssueShortlist<Diagnostic>,
    // bounded: RECOGNIZED digests.
    seen:      std::collections::HashSet<u64>,
    /// In how many places a page has each link that is an issue.
    // bounded: RECOGNIZED digests.
    links: std::collections::HashMap<u64, usize>,
}

/// The digest by which an issue is recognized when it is found again.
fn digest(issue: impl std::hash::Hash) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hasher = DefaultHasher::new();
    issue.hash(&mut hasher);
    hasher.finish()
}

impl Reported {
    /// Whether `issue` is reported for the first time.
    fn first(&mut self, issue: &Diagnostic) -> bool {
        self.is_new(digest(format!("{issue:?}")))
    }

    fn is_new(&mut self, digest: u64) -> bool {
        if self.seen.len() < RECOGNIZED {
            self.seen.insert(digest)
        } else {
            !self.seen.contains(&digest)
        }
    }

    /// What the places of one link on one page have in common.
    fn link(issue: &Diagnostic) -> u64 {
        digest((
            &issue.code,
            &issue.reference,
            format!("{:?}", issue.location),
        ))
    }

    /// Whether the link that `issue` is about is the first on its page to
    /// have it. `place` tells the comment that has the link from others.
    fn first_link(&mut self, issue: &Diagnostic, place: &str) -> bool {
        let link = Self::link(issue);
        if !self.is_new(digest((link, place))) {
            return false
        }
        if self.links.len() >= RECOGNIZED && !self.links.contains_key(&link) {
            return true
        }
        let places = self.links.entry(link).or_default();
        *places += 1;
        *places == 1
    }

    /// `issue`, with the number of places when it is about a link in several.
    fn counted(&self, issue: &Diagnostic) -> Diagnostic {
        let mut issue = issue.clone();
        if let Some(places @ 2..) = self.links.get(&Self::link(&issue)) {
            issue.message.push_str(&format!(
                " (the same link is in {places} places on this page)"
            ));
        }
        issue
    }
}

impl IssueLedger {
    /// An empty ledger deciding under `policy`.
    pub fn new(
        policy: BuildPolicy,
        severities: super::issue_severity::SeverityOverrides,
    ) -> Self {
        Self { policy, severities, issues: Default::default() }
    }

    /// Report `issue`: a fail-fast build stops with it; otherwise it is kept
    /// once for the quality report.
    pub fn report(&self, issue: Diagnostic) -> Result<()> {
        let issue = self.policy.admit(self.severities.apply(issue))?;
        let mut reported = self
            .issues
            .lock()
            .map_err(|_| anyhow::anyhow!("issue ledger lock poisoned"))?;
        if reported.first(&issue) {
            reported.shortlist.offer(issue.severity, issue);
        }
        Ok(())
    }

    /// Report `issue`, about a link in the comment or text `place` of a page.
    /// The same link elsewhere on that page is counted with it.
    pub fn report_link(&self, issue: Diagnostic, place: &str) -> Result<()> {
        let issue = self.policy.admit(self.severities.apply(issue))?;
        let mut reported = self
            .issues
            .lock()
            .map_err(|_| anyhow::anyhow!("issue ledger lock poisoned"))?;
        if reported.first_link(&issue, place) {
            reported.shortlist.offer(issue.severity, issue);
        }
        Ok(())
    }

    /// The issues reported so far, in report order, with a summary of those
    /// beyond the budget.
    pub fn issues(&self) -> Result<Vec<Diagnostic>> {
        let reported = self
            .issues
            .lock()
            .map_err(|_| anyhow::anyhow!("issue ledger lock poisoned"))?;
        // bounded: the shortlist and its summary.
        let mut issues: Vec<_> = reported
            .shortlist
            .iter()
            .map(|issue| reported.counted(issue))
            .collect();
        issues.extend(reported.shortlist.summary("website"));
        issues.sort_by(|a, b| {
            b.severity
                .cmp(&a.severity)
                .then(a.code.cmp(&b.code))
                .then(a.reference.cmp(&b.reference))
        });
        Ok(issues)
    }
}

impl fmt::Display for BuildPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lenient => f.write_str("lenient"),
            Self::Strict { threshold } => write!(f, "strict={threshold}"),
            Self::FailFast => f.write_str("fail-fast"),
        }
    }
}

impl FromStr for BuildPolicy {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "lenient" => Ok(Self::Lenient),
            "strict" => Ok(Self::Strict { threshold: Severity::Error }),
            "fail-fast" => Ok(Self::FailFast),
            other => {
                match other.strip_prefix("strict=") {
                    Some(threshold) => {
                        Ok(Self::Strict { threshold: threshold.parse()? })
                    },
                    None => {
                        bail!(
                            "build policy must be lenient, strict, \
                             strict=SEVERITY or fail-fast, not {other}"
                        )
                    },
                }
            },
        }
    }
}

impl Serialize for BuildPolicy {
    fn serialize<S: Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for BuildPolicy {
    fn deserialize<D: Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{BuildPolicy, Verdict},
        crate::diagnostics::{Diagnostic, Severity},
    };

    fn issue(severity: Severity) -> Diagnostic {
        Diagnostic::new(
            severity,
            "test-issue",
            "A test issue.",
            "urn:test",
        )
    }

    #[test]
    fn a_ledger_counts_the_issues_beyond_its_budget() {
        let ledger = super::IssueLedger::new(
            BuildPolicy::Lenient,
            super::super::issue_severity::SeverityOverrides::default(),
        );
        // Each is found twice, also those that are only counted.
        for number in (0..1500).chain(0..1500) {
            ledger
                .report(Diagnostic::new(
                    Severity::Error,
                    "test-issue",
                    format!("Issue {number}."),
                    "urn:test",
                ))
                .unwrap();
        }
        let issues = ledger.issues().unwrap();
        assert_eq!(issues.len(), 1024);
        assert!(issues.iter().any(|issue| {
            issue.code == "quality-issues-not-listed" &&
                issue.message.starts_with("477 further")
        }));
        let policy = BuildPolicy::Strict { threshold: Severity::Error };
        assert_eq!(
            policy.verdict(&issues).summary(None),
            "1,500 quality issue(s), 1,023 of them listed in the report, \
             1,500 at or above error"
        );
    }

    #[test]
    fn a_link_in_several_places_of_a_page_is_one_issue() {
        let ledger = super::IssueLedger::default();
        for (page, place) in [
            ("quay.md", "crane"),
            ("quay.md", "hook"),
            // Found again.
            ("quay.md", "hook"),
            ("pier.md", "crane"),
        ] {
            let issue = Diagnostic::new(
                Severity::Error,
                "test-issue",
                format!("Unknown in {place}"),
                "Anchor",
            )
            .at(crate::diagnostics::SourceLocation::file(page));
            ledger.report_link(issue, place).unwrap();
        }
        let messages: Vec<_> = ledger
            .issues()
            .unwrap()
            .into_iter()
            .map(|issue| issue.message)
            .collect();
        assert_eq!(messages.len(), 2, "{messages:?}");
        assert!(messages.contains(&"Unknown in crane".to_owned()));
        assert!(
            messages.contains(
                &"Unknown in crane (the same link is in 2 places on this page)"
                    .to_owned()
            )
        );
    }

    #[test]
    fn flags_select_one_policy() {
        assert_eq!(
            BuildPolicy::from_flags(None, false),
            BuildPolicy::Lenient
        );
        assert_eq!(
            BuildPolicy::from_flags(Some(Severity::Warning), false),
            BuildPolicy::Strict { threshold: Severity::Warning }
        );
        assert_eq!(
            BuildPolicy::from_flags(None, true),
            BuildPolicy::FailFast
        );
    }

    #[test]
    fn only_fail_fast_stops_at_an_issue() {
        assert!(BuildPolicy::Lenient.admit(issue(Severity::Error)).is_ok());
        assert!(
            BuildPolicy::Strict { threshold: Severity::Warning }
                .admit(issue(Severity::Error))
                .is_ok()
        );
        let error = BuildPolicy::FailFast
            .admit(issue(Severity::Warning))
            .expect_err("fail-fast stops");
        assert!(format!("{error:#}").contains("test-issue"));
        assert!(
            BuildPolicy::FailFast.admit(issue(Severity::Info)).is_ok(),
            "review findings never stop a build"
        );
    }

    #[test]
    fn strict_fails_only_at_or_above_its_threshold() {
        let issues = [issue(Severity::Warning)];
        assert_eq!(
            BuildPolicy::Lenient.verdict(&issues),
            Verdict::Reported { issues: 1, listed: 1 }
        );
        assert_eq!(
            BuildPolicy::Strict { threshold: Severity::Error }.verdict(&issues),
            Verdict::Reported { issues: 1, listed: 1 }
        );
        assert_eq!(
            BuildPolicy::Strict { threshold: Severity::Warning }
                .verdict(&issues),
            Verdict::Failed {
                issues:    1,
                listed:    1,
                failing:   1,
                threshold: Severity::Warning,
            }
        );
        assert_eq!(
            BuildPolicy::Strict { threshold: Severity::Error }.verdict(&[]),
            Verdict::Clean
        );
    }

    #[test]
    fn policies_round_trip_through_text() -> anyhow::Result<()> {
        for policy in [
            BuildPolicy::Lenient,
            BuildPolicy::Strict { threshold: Severity::Error },
            BuildPolicy::Strict { threshold: Severity::Warning },
            BuildPolicy::FailFast,
        ] {
            assert_eq!(policy.to_string().parse::<BuildPolicy>()?, policy);
        }
        assert_eq!(
            "strict".parse::<BuildPolicy>()?,
            BuildPolicy::Strict { threshold: Severity::Error }
        );
        assert!("keep-going".parse::<BuildPolicy>().is_err());
        Ok(())
    }
}
