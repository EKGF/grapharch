//! How many quality issues a publication lists individually. The most severe
//! are listed, whatever order they are found in; the others are counted by
//! severity and kind and reported as one summary issue as severe as the most
//! severe of them, so a strict build still fails on an issue it does not list.
use {
    crate::diagnostics::{Diagnostic, Severity, UnlistedIssues},
    std::collections::BTreeMap,
};

/// The quality issues a publication lists individually: with the summary,
/// the 1024 a publication's report reads.
const LISTED: usize = 1023;
/// The code of the summary of the issues that are not listed.
pub(crate) const NOT_LISTED: &str = "quality-issues-not-listed";

/// Most kinds of one severity the summary counts one by one. Shapes may
/// state any number.
const KINDS: usize = 256;
/// What the summary counts the issues of the kinds beyond [`KINDS`] as.
const OTHER: &str = "other-kinds";

/// Something that a shortlist counts by its kind of issue.
pub trait Kinded {
    /// The code of the issue's kind.
    fn kind(&self) -> &str;
}

impl Kinded for Diagnostic {
    fn kind(&self) -> &str { &self.code }
}

/// How the message of an issue ends that has more values than it lists.
pub const FURTHER_VALUES: &str = "Further values are not listed here.";

/// What became of an issue offered to a shortlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    /// It is listed, unless a more severe one takes its place later.
    Listed,
    /// It is only counted.
    Counted,
}

/// The issues to list, most severe first and otherwise in the order they
/// were offered, and the number of the others.
#[derive(Debug)]
pub struct IssueShortlist<T> {
    /// By severity: info, warning, error.
    // bounded: LISTED over all three.
    listed: [Vec<T>; 3],
    /// The number of issues that are only counted, by severity and kind.
    // bounded: KINDS and OTHER of each severity.
    unlisted: [BTreeMap<String, usize>; 3],
    capacity: usize,
}

impl<T: Kinded> Default for IssueShortlist<T> {
    fn default() -> Self { Self::with_capacity(LISTED) }
}

impl<T: Kinded> IssueShortlist<T> {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            listed: [Vec::new(), Vec::new(), Vec::new()],
            unlisted: Default::default(),
            capacity,
        }
    }

    /// Offer an issue of `severity`. A full list takes it only in place of
    /// the last of its least severe issues, when that one is less severe.
    pub fn offer(&mut self, severity: Severity, issue: T) -> Admission {
        let severity = severity as usize;
        if self.listed.iter().map(Vec::len).sum::<usize>() >= self.capacity {
            let Some(least) =
                (0..severity).find(|rank| !self.listed[*rank].is_empty())
            else {
                self.omit(severity, &issue);
                return Admission::Counted;
            };
            if let Some(last) = self.listed[least].pop() {
                self.omit(least, &last);
            }
        }
        self.listed[severity].push(issue);
        Admission::Listed
    }

    fn omit(&mut self, severity: usize, issue: &T) {
        let kinds = &mut self.unlisted[severity];
        let kind = if kinds.contains_key(issue.kind()) || kinds.len() < KINDS {
            issue.kind()
        } else {
            OTHER
        };
        if let Some(count) = kinds.get_mut(kind) {
            *count += 1;
        } else {
            kinds.insert(kind.to_owned(), 1);
        }
    }

    /// The number of issues of `severity` that are only counted.
    fn count(&self, severity: Severity) -> usize {
        self.unlisted[severity as usize].values().sum()
    }

    /// The kinds that are only counted, the most frequent first.
    fn kinds(&self) -> String {
        let mut total: BTreeMap<&str, usize> = BTreeMap::new(); // bounded: KINDS.
        for (kind, count) in self.unlisted.iter().flatten() {
            *total.entry(kind).or_default() += count;
        }
        let rest = total.remove(OTHER);
        let mut kinds: Vec<_> = total.into_iter().collect(); // bounded: KINDS.
        kinds.sort_by_key(|(kind, count)| (std::cmp::Reverse(*count), *kind));
        let mut text = kinds
            .iter()
            .map(|(kind, count)| format!("{count} {kind}"))
            .collect::<Vec<_>>()
            .join(", "); // bounded: KINDS.
        if let Some(rest) = rest {
            text.push_str(&format!(" and {rest} of other kinds"));
        }
        text
    }

    /// The listed issues, most severe first.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.listed.iter().rev().flatten()
    }

    /// The listed issues, most severe first, and the summary of the others,
    /// about `reference`.
    pub fn finish(self, reference: &str) -> (Vec<T>, Option<Diagnostic>) {
        let summary = self.summary(reference);
        // bounded: LISTED.
        (
            self.listed.into_iter().rev().flatten().collect(),
            summary,
        )
    }

    /// The summary of the issues that are only counted, about `reference`.
    pub fn summary(&self, reference: &str) -> Option<Diagnostic> {
        const SEVERITIES: [Severity; 3] =
            [Severity::Error, Severity::Warning, Severity::Info];
        let severity = SEVERITIES
            .into_iter()
            .find(|severity| self.count(*severity) > 0)?;
        let [error, warning, info] =
            SEVERITIES.map(|severity| self.count(severity));
        let omitted = error + warning + info;
        let unlisted = SEVERITIES
            .into_iter()
            .flat_map(|severity| {
                self.unlisted[severity as usize].iter().map(
                    move |(code, count)| {
                        UnlistedIssues {
                            severity,
                            code: code.clone(),
                            count: *count,
                        }
                    },
                )
            })
            .collect(); // bounded: KINDS and OTHER of each severity.
        Some(
            Diagnostic::new(
                severity,
                NOT_LISTED,
                format!(
                    "{omitted} further quality issues are not listed: {error} \
                     errors, {warning} warnings and {info} informational \
                     findings. By kind: {}. The report lists {} issues, the \
                     most severe first.",
                    self.kinds(),
                    self.capacity
                ),
                reference,
            )
            .standing_for(unlisted)
            .suggest(
                "Fix the listed issues and build again to list the next ones.",
            ),
        )
    }
}

impl IssueShortlist<Diagnostic> {
    /// `issues`, or as many as a report lists with a summary of the rest. A
    /// summary among them keeps its place: it counts issues that are gone.
    pub fn fit(issues: Vec<Diagnostic>, reference: &str) -> Vec<Diagnostic> {
        if issues.len() <= LISTED + 1 {
            return issues;
        }
        let (mut kept, issues): (Vec<_>, Vec<_>) = issues
            .into_iter()
            .partition(|issue| issue.code == NOT_LISTED);
        let mut shortlist = Self::with_capacity(LISTED - kept.len());
        for issue in issues {
            shortlist.offer(issue.severity, issue);
        }
        let (mut listed, summary) = shortlist.finish(reference);
        listed.append(&mut kept);
        listed.extend(summary);
        listed
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{Admission, IssueShortlist, LISTED},
        crate::diagnostics::{Diagnostic, Severity, UnlistedIssues},
    };

    /// A numbered issue whose kind is whether its number is even.
    impl super::Kinded for usize {
        fn kind(&self) -> &str {
            if self.is_multiple_of(2) {
                "even"
            } else {
                "odd"
            }
        }
    }

    fn issues(count: usize, severity: Severity) -> Vec<Diagnostic> {
        vec![Diagnostic::new(severity, "example", "An issue.", ""); count]
    }

    #[test]
    fn a_long_list_is_cut_with_a_summary() {
        assert_eq!(
            IssueShortlist::fit(issues(1024, Severity::Info), "").len(),
            1024
        );
        let cut = IssueShortlist::fit(issues(1500, Severity::Info), "");
        assert_eq!(cut.len(), 1024);
        assert!(cut[1023].message.starts_with("477 further"));
        assert_eq!(cut[1023].unlisted, [UnlistedIssues {
            severity: Severity::Info,
            code:     "example".into(),
            count:    477,
        }]);
    }

    #[test]
    fn an_earlier_summary_is_never_cut() {
        let mut plan = IssueShortlist::fit(issues(1500, Severity::Info), "");
        plan.extend(issues(5, Severity::Error));
        let cut = IssueShortlist::fit(plan, "");
        assert_eq!(cut.len(), 1024);
        assert_eq!(cut[4].severity, Severity::Error);
        for count in ["477 further", "6 further"] {
            assert!(
                cut.iter().any(|issue| issue.message.starts_with(count)),
                "{count}"
            );
        }
    }

    #[test]
    fn a_severe_issue_takes_the_place_of_the_last_of_the_least_severe() {
        let mut shortlist = IssueShortlist::default();
        for number in 0..LISTED {
            shortlist.offer(Severity::Info, number);
        }
        assert_eq!(
            shortlist.offer(Severity::Info, 9000),
            Admission::Counted
        );
        assert_eq!(
            shortlist.offer(Severity::Error, 9001),
            Admission::Listed
        );
        assert_eq!(
            shortlist.offer(Severity::Warning, 9002),
            Admission::Listed
        );
        let summary = shortlist.summary("").unwrap();
        assert_eq!(summary.severity, Severity::Info);
        assert!(
            summary.message.starts_with(
                "3 further quality issues are not listed: 0 errors, 0 warnings"
            ),
            "{}",
            summary.message
        );
        // The two that made room and the one that found none.
        assert!(
            summary.message.contains("By kind: 2 even, 1 odd."),
            "{}",
            summary.message
        );
        let (listed, _) = shortlist.finish("");
        assert_eq!(listed.len(), LISTED);
        assert_eq!(listed[..3], [9001, 9002, 0]);
        assert_eq!(listed.last(), Some(&(LISTED - 3)));
    }

    #[test]
    fn the_summary_is_as_severe_as_the_worst_issue_it_counts() {
        let mut shortlist = IssueShortlist::default();
        for _ in 0..LISTED {
            shortlist.offer(Severity::Error, 0);
        }
        assert!(shortlist.summary("urn:example:project").is_none());
        for severity in [Severity::Info, Severity::Warning, Severity::Error] {
            shortlist.offer(severity, 0);
            assert_eq!(
                shortlist.summary("urn:example:project").unwrap().severity,
                severity
            );
        }
    }

    #[test]
    fn the_summary_counts_a_limited_number_of_kinds() {
        let mut shortlist = IssueShortlist::with_capacity(0);
        for number in 0..super::KINDS + 3 {
            let code = format!("kind-{number:04}");
            shortlist.offer(
                Severity::Info,
                Diagnostic::new(Severity::Info, code, "An issue.", ""),
            );
        }
        let message = shortlist.summary("").unwrap().message;
        assert!(message.contains("By kind: 1 kind-0000, 1 kind-0001"));
        assert!(
            message.contains("and 3 of other kinds."),
            "{message}"
        );
    }
}
