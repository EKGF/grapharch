//! How a command prints quality issues: a few lines for each kind, or all.
use {
    crate::{
        build_policy::Verdict,
        diagnostics::{Diagnostic, Severity},
    },
    anyhow::{Result, bail},
    std::{
        cmp::Reverse,
        collections::{BTreeMap, HashMap},
        fmt::{self, Write},
    },
};

/// Most bytes of an example. The report has the whole text.
const EXAMPLE: usize = 240;
/// Most bytes of the only issue of its kind, which includes how to mend it.
const ONLY: usize = 1000;

/// Which issues a command prints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IssueListing {
    /// A line for each kind with its count, and a few examples.
    #[default]
    Summary,
    /// Every issue in full.
    All,
}

impl IssueListing {
    /// Print `issues`, errors first. More examples are given of the issues
    /// that fail a build: those at or above `failing`.
    pub fn of<'a>(
        self,
        issues: impl IntoIterator<Item = &'a Diagnostic>,
        failing: Option<Severity>,
    ) -> ListedIssues<'a> {
        let mut kinds: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for issue in issues {
            kinds
                .entry((Reverse(issue.severity), issue.code.as_str()))
                .or_default()
                .push(issue);
        }
        ListedIssues { listing: self, kinds, failing }
    }

    fn examples(self, severity: Severity, failing: Option<Severity>) -> usize {
        match self {
            Self::All => usize::MAX,
            Self::Summary if failing.is_some_and(|least| severity >= least) => {
                10
            },
            Self::Summary if severity == Severity::Info => 1,
            Self::Summary => 3,
        }
    }
}

/// The text that lists issues, one line or more for each kind.
pub struct ListedIssues<'a> {
    listing: IssueListing,
    // bounded: the issues of the publications of one build.
    kinds:   BTreeMap<(Reverse<Severity>, &'a str), Vec<&'a Diagnostic>>,
    failing: Option<Severity>,
}

impl ListedIssues<'_> {
    /// Whether issues are counted only.
    pub fn is_shortened(&self) -> bool {
        self.kinds.iter().any(|((severity, _), issues)| {
            issues.len() > self.listing.examples(severity.0, self.failing)
        })
    }

    /// Fail as `verdict` says, naming the kinds of issue that are the reason.
    pub fn ensure_passed(&self, verdict: Verdict) -> Result<()> {
        const NAMED: usize = 10;
        let Err(failure) = verdict.ensure_passed() else {
            return Ok(());
        };
        let reasons = || {
            self.kinds.iter().filter(|((severity, _), _)| {
                self.failing.is_some_and(|least| severity.0 >= least)
            })
        };
        let named = reasons()
            .take(NAMED)
            .map(|((_, code), issues)| format!("{} {code}", issues.len()))
            .collect::<Vec<_>>() // bounded: NAMED.
            .join(", ");
        let others = match reasons().count().saturating_sub(NAMED) {
            0 => String::new(),
            count => format!(" and {count} other kinds"),
        };
        bail!("{failure}: {named}{others}")
    }

    /// The text of `issue` on one line, of about `length` bytes at most.
    fn example(issue: &Diagnostic, length: usize) -> String {
        let text = issue.detail();
        // bounded: `length` and the mark that text was left out.
        let mut line = String::new();
        for word in text.split_whitespace() {
            if line.len() + word.len() > length {
                line.push('…');
                break;
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        line
    }
}

impl fmt::Display for ListedIssues<'_> {
    /// Every line ends with a line break.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for ((severity, code), issues) in &self.kinds {
            let severity = severity.0;
            if self.listing == IssueListing::All {
                for issue in issues {
                    writeln!(f, "{issue}")?;
                }
                continue;
            }
            write!(f, "{severity}: {code}: ")?;
            if let [issue] = issues.as_slice() {
                writeln!(f, "{}", Self::example(issue, ONLY))?;
                continue;
            }
            let shown = self.listing.examples(severity, self.failing);
            writeln!(
                f,
                "{} issues{}",
                issues.len(),
                if issues.len() > shown {
                    ", for example"
                } else {
                    ""
                }
            )?;
            for issue in issues.iter().take(shown) {
                writeln!(f, "  {}", Self::example(issue, EXAMPLE))?;
            }
        }
        Ok(())
    }
}

/// What makes an issue the same one in the next build. Its line does not: an
/// edit above it moves it.
type Identity<'a> = (
    Severity,
    &'a str,
    &'a str,
    &'a str,
    Option<&'a str>,
);

/// The difference between the issues of two builds.
pub struct IssueChange<'a> {
    // bounded: the issues of the later build.
    pub new:    Vec<&'a Diagnostic>,
    // bounded: the issues of the earlier build.
    pub solved: Vec<&'a Diagnostic>,
}

impl<'a> IssueChange<'a> {
    pub fn between(before: &'a [Diagnostic], after: &'a [Diagnostic]) -> Self {
        Self {
            new:    Self::missing_in(before, after),
            solved: Self::missing_in(after, before),
        }
    }

    /// The members of `issues` that `others` has no counterpart for.
    fn missing_in(
        others: &'a [Diagnostic],
        issues: &'a [Diagnostic],
    ) -> Vec<&'a Diagnostic> {
        // bounded: the issues of one build.
        let mut known: HashMap<Identity<'a>, usize> = HashMap::new();
        for issue in others {
            *known.entry(Self::identity(issue)).or_default() += 1;
        }
        issues
            .iter()
            .filter(|issue| {
                match known.get_mut(&Self::identity(issue)) {
                    Some(count) if *count > 0 => {
                        *count -= 1;
                        false
                    },
                    _ => true,
                }
            })
            .collect()
    }

    fn identity(issue: &'a Diagnostic) -> Identity<'a> {
        (
            issue.severity,
            &issue.code,
            &issue.reference,
            &issue.message,
            issue.location.as_ref().map(|place| place.file.as_str()),
        )
    }

    /// What changed, as `listing` prints it.
    pub fn text(
        &self,
        listing: IssueListing,
        failing: Option<Severity>,
    ) -> String {
        let mut text = String::new();
        for (title, issues) in [("New", &self.new), ("Solved", &self.solved)] {
            if !issues.is_empty() {
                // Writing to a string does not fail.
                let _ = write!(
                    text,
                    "{title}:\n{}",
                    listing.of(issues.iter().copied(), failing)
                );
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::{build_policy::BuildPolicy, diagnostics::SourceLocation},
    };

    fn issue(severity: Severity, code: &str, line: u32) -> Diagnostic {
        Diagnostic::new(severity, code, format!("berth {line}"), "")
            .at(SourceLocation::line("quay.md", line))
    }

    fn many() -> Vec<Diagnostic> {
        (1..=2048)
            .map(|line| issue(Severity::Info, "no-label", line))
            .chain(
                (1..=5).map(|line| issue(Severity::Warning, "no-page", line)),
            )
            .chain((1..=12).map(|line| issue(Severity::Error, "broken", line)))
            .chain([issue(Severity::Error, "cut", 7)])
            .collect()
    }

    #[test]
    fn thousands_of_issues_become_a_few_lines() {
        let issues = many();
        let listed = IssueListing::Summary.of(&issues, None);
        assert!(listed.is_shortened());
        assert_eq!(
            listed.to_string(),
            "error: broken: 12 issues, for example\n  quay.md:1: berth 1\n  \
             quay.md:2: berth 2\n  quay.md:3: berth 3\nerror: cut: quay.md:7: \
             berth 7\nwarning: no-page: 5 issues, for example\n  quay.md:1: \
             berth 1\n  quay.md:2: berth 2\n  quay.md:3: berth 3\ninfo: \
             no-label: 2048 issues, for example\n  quay.md:1: berth 1\n"
        );
        let strict = IssueListing::Summary.of(&issues, Some(Severity::Error));
        assert!(strict.to_string().contains("quay.md:10: berth 10"));
        let policy = BuildPolicy::Strict { threshold: Severity::Error };
        assert_eq!(
            strict
                .ensure_passed(policy.verdict(&issues))
                .unwrap_err()
                .to_string(),
            "strict build failed: 13 quality issue(s) at or above error: 12 \
             broken, 1 cut"
        );
        let all = IssueListing::All.of(&issues, None);
        assert!(!all.is_shortened());
        assert_eq!(all.to_string().lines().count(), issues.len());
    }

    #[test]
    fn an_example_is_one_short_line() {
        let long = Diagnostic::new(
            Severity::Error,
            "invalid",
            format!("first\nsecond {}", "word ".repeat(400)),
            "",
        );
        let text = |issues: &[&Diagnostic]| {
            IssueListing::Summary
                .of(issues.iter().copied(), None)
                .to_string()
        };
        let several = text(&[&long, &long]);
        assert!(
            several.lines().all(|line| line.len() < 300),
            "{several}"
        );
        assert!(several.ends_with("…\n"));
        // The only one of its kind may say more.
        let only = text(&[&long]);
        assert_eq!(only.lines().count(), 1);
        assert!(only.starts_with("error: invalid: first second word"));
        assert!(only.len() > 900 && only.len() < 1100);
    }

    #[test]
    fn a_rebuild_tells_only_what_changed() {
        let before = [
            issue(Severity::Error, "broken", 1),
            Diagnostic::new(Severity::Info, "no-label", "crane", "urn:a"),
        ];
        let mut moved = before[1].clone();
        moved.location = None;
        let mut below = before[0].clone();
        below.location = Some(SourceLocation::line("quay.md", 9));
        let same = [below.clone(), moved];
        let unchanged = IssueChange::between(&before, &same);
        assert_eq!(unchanged.text(IssueListing::Summary, None), "");
        // The same issue a second time is new.
        let after = [below.clone(), below];
        assert_eq!(
            IssueChange::between(&before, &after)
                .text(IssueListing::Summary, None),
            "New:\nerror: broken: quay.md:9: berth 1\nSolved:\ninfo: \
             no-label: [urn:a] crane\n"
        );
    }
}
