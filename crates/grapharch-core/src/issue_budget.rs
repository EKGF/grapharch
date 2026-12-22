//! How many quality issues a publication lists individually. Beyond the
//! budget, issues are counted by severity and reported as one summary issue
//! as severe as the most severe of them, so a strict build still fails on
//! an issue it does not list.
use crate::diagnostics::{Diagnostic, Severity};

/// The quality issues a publication lists individually: with the summary,
/// the 1024 a publication's report reads.
const LISTED: usize = 1023;

/// The issues listed so far and those counted beyond the budget.
#[derive(Debug, Default)]
pub struct IssueBudget {
    listed:  usize,
    /// Issues beyond the budget, by severity: info, warning, error.
    omitted: [usize; 3],
}

impl IssueBudget {
    /// Whether an issue of `severity` is listed; otherwise it is counted.
    pub fn admit(&mut self, severity: Severity) -> bool {
        if self.listed < LISTED {
            self.listed += 1;
            return true;
        }
        self.omitted[severity as usize] += 1;
        false
    }

    /// `issues`, or as many as the budget lists, the most severe first, with
    /// a summary of the rest.
    pub fn fit(issues: Vec<Diagnostic>, reference: &str) -> Vec<Diagnostic> {
        if issues.len() <= LISTED + 1 {
            return issues;
        }
        let mut issues = issues;
        issues.sort_by_key(|issue| std::cmp::Reverse(issue.severity));
        let mut budget = Self::default();
        let mut listed: Vec<Diagnostic> = issues
            .into_iter()
            .filter(|issue| budget.admit(issue.severity))
            .collect(); // bounded: LISTED.
        listed.extend(budget.summary(reference));
        listed
    }

    /// The summary of the issues beyond the budget, about `reference`.
    pub fn summary(&self, reference: &str) -> Option<Diagnostic> {
        let omitted: usize = self.omitted.iter().sum();
        let severity = [Severity::Error, Severity::Warning, Severity::Info]
            .into_iter()
            .find(|severity| self.omitted[*severity as usize] > 0)?;
        let [info, warning, error] = self.omitted;
        Some(
            Diagnostic::new(
                severity,
                "quality-issues-not-listed",
                format!(
                    "{omitted} further quality issues are not listed: {error} \
                     errors, {warning} warnings and {info} informational \
                     findings. The report lists the first {LISTED}."
                ),
                reference,
            )
            .suggest(
                "Fix the listed issues and build again to list the next ones.",
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{IssueBudget, LISTED},
        crate::diagnostics::{Diagnostic, Severity},
    };

    #[test]
    fn a_long_list_is_cut_to_the_budget_with_a_summary() {
        let issues = |count: usize| {
            vec![
                Diagnostic::new(Severity::Info, "example", "An issue.", "");
                count
            ]
        };
        assert_eq!(IssueBudget::fit(issues(1024), "").len(), 1024);
        let cut = IssueBudget::fit(issues(1500), "");
        assert_eq!(cut.len(), 1024);
        assert!(cut[1023].message.starts_with("477 further"));
        let mut mixed = issues(1500);
        mixed.push(Diagnostic::new(
            Severity::Error,
            "large",
            "Too large.",
            "",
        ));
        assert_eq!(IssueBudget::fit(mixed, "")[0].code, "large");
    }

    #[test]
    fn issues_beyond_the_budget_are_counted_as_severely_as_the_worst() {
        let mut budget = IssueBudget::default();
        for _ in 0..LISTED {
            assert!(budget.admit(Severity::Error));
        }
        assert!(budget.summary("urn:example:project").is_none());
        assert!(!budget.admit(Severity::Info));
        assert!(!budget.admit(Severity::Info));
        let summary = budget.summary("urn:example:project").unwrap();
        assert_eq!(summary.severity, Severity::Info);
        assert!(!budget.admit(Severity::Warning));
        let summary = budget.summary("urn:example:project").unwrap();
        assert_eq!(summary.severity, Severity::Warning);
        assert!(
            summary.message.starts_with("3 further quality issues"),
            "{}",
            summary.message
        );
    }
}
