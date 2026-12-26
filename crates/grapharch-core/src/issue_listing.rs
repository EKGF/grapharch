//! How a command prints quality issues: a few lines for each kind, or all.
use {
    crate::{
        build_policy::Verdict,
        diagnostics::{Diagnostic, Grouped, Severity},
    },
    anyhow::{Result, bail},
    std::{
        cmp::Reverse,
        collections::{BTreeMap, BTreeSet, HashMap},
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
        ListedIssues {
            listing: self,
            kinds: Kinds::of(issues),
            failing,
            of: Issues::Reported,
        }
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

/// The issues of one kind and severity.
#[derive(Clone, Debug, Default)]
struct Kind<'a> {
    // bounded: the issues the publications of one build list.
    listed:   Vec<&'a Diagnostic>,
    /// The number of the others.
    unlisted: usize,
}

impl Kind<'_> {
    fn total(&self) -> usize { self.listed.len() + self.unlisted }
}

/// Issues by severity, the most severe first, and by code. An issue that
/// stands for others is not one itself: it adds their number to their kinds.
#[derive(Clone, Debug, Default)]
struct Kinds<'a>(
    // bounded: the kinds of issue of one build.
    BTreeMap<(Reverse<Severity>, &'a str), Kind<'a>>,
);

impl<'a> Kinds<'a> {
    fn of(issues: impl IntoIterator<Item = &'a Diagnostic>) -> Self {
        let mut kinds = Self::default();
        for issue in issues {
            for unlisted in &issue.unlisted {
                kinds.entry(unlisted.severity, &unlisted.code).unlisted +=
                    unlisted.count;
            }
            if !issue.is_summary() {
                kinds.entry(issue.severity, &issue.code).listed.push(issue);
            }
        }
        kinds
    }

    fn entry(&mut self, severity: Severity, code: &'a str) -> &mut Kind<'a> {
        self.0.entry((Reverse(severity), code)).or_default()
    }
}

fn noun(count: usize) -> &'static str {
    if count == 1 { "issue" } else { "issues" }
}

/// What listed issues are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Issues {
    /// Those of a build, in its report.
    Reported,
    /// The difference between two builds.
    Changed,
}

/// The text that lists issues, one line or more for each kind.
pub struct ListedIssues<'a> {
    listing: IssueListing,
    kinds:   Kinds<'a>,
    failing: Option<Severity>,
    of:      Issues,
}

impl ListedIssues<'_> {
    /// How to see more than is printed, for the end of the last line.
    pub fn hint(&self) -> &'static str {
        let shortened = self.kinds.0.iter().any(|((severity, _), kind)| {
            kind.listed.len() > self.listing.examples(severity.0, self.failing)
        });
        if !shortened {
            ""
        } else if self.kinds.0.values().any(|kind| kind.unlisted > 0) {
            "; --verbose lists every issue in the report"
        } else {
            "; --verbose lists every issue"
        }
    }

    /// Fail as `verdict` says, naming the kinds of issue that are the reason.
    pub fn ensure_passed(&self, verdict: Verdict) -> Result<()> {
        const NAMED: usize = 10;
        let Err(failure) = verdict.ensure_passed() else {
            return Ok(());
        };
        let reasons = || {
            self.kinds.0.iter().filter(|((severity, _), _)| {
                self.failing.is_some_and(|least| severity.0 >= least)
            })
        };
        let named = reasons()
            .take(NAMED)
            .map(|((_, code), kind)| {
                format!("{} {code}", Grouped(kind.total()))
            })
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
        for ((severity, code), kind) in &self.kinds.0 {
            let severity = severity.0;
            let Kind { listed, unlisted } = kind;
            if self.listing == IssueListing::All {
                for issue in listed {
                    writeln!(f, "{issue}")?;
                }
                if *unlisted > 0 {
                    writeln!(
                        f,
                        "{severity}: {code}: {} {}{} that the report does not \
                         list",
                        Grouped(*unlisted),
                        if listed.is_empty() { "" } else { "further " },
                        noun(*unlisted)
                    )?;
                }
                continue;
            }
            write!(f, "{severity}: {code}: ")?;
            if let ([issue], 0) = (listed.as_slice(), *unlisted) {
                writeln!(f, "{}", Self::example(issue, ONLY))?;
                continue;
            }
            let shown = self.listing.examples(severity, self.failing);
            match (self.of, *unlisted) {
                (_, 0) => write!(f, "{} issues", Grouped(kind.total()))?,
                (Issues::Reported, _) => {
                    write!(
                        f,
                        "{} issues, {} of them listed in the report",
                        Grouped(kind.total()),
                        Grouped(listed.len())
                    )?;
                },
                // One that is not listed cannot be compared.
                (Issues::Changed, _) => {
                    let total = kind.total();
                    write!(f, "at least {} {}", Grouped(total), noun(total))?;
                },
            }
            writeln!(
                f,
                "{}",
                if !listed.is_empty() && kind.total() > shown {
                    ", for example"
                } else {
                    ""
                }
            )?;
            for issue in listed.iter().take(shown) {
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

/// The difference between the issues of two builds. When a report does not
/// list every issue of a kind, only their number tells what changed: an issue
/// that enters or leaves the list is neither new nor solved.
pub struct IssueChange<'a> {
    new:    Kinds<'a>,
    solved: Kinds<'a>,
}

impl<'a> IssueChange<'a> {
    /// What changed from `before` to `after`.
    pub fn between(before: &'a [Diagnostic], after: &'a [Diagnostic]) -> Self {
        let (before, after) = (Kinds::of(before), Kinds::of(after));
        let mut change =
            Self { new: Kinds::default(), solved: Kinds::default() };
        let keys: BTreeSet<_> =
            before.0.keys().chain(after.0.keys()).copied().collect(); // bounded: the kinds of issue of two builds.
        for key in keys {
            let none = Kind::default();
            let earlier = before.0.get(&key).unwrap_or(&none);
            let later = after.0.get(&key).unwrap_or(&none);
            let (new, solved) = Self::of_kind(earlier, later);
            for (kinds, kind) in
                [(&mut change.new, new), (&mut change.solved, solved)]
            {
                if kind.total() > 0 {
                    kinds.0.insert(key, kind);
                }
            }
        }
        change
    }

    /// The new and the solved issues of one kind: those that are known to be
    /// so, and the least number of others that explains both totals.
    fn of_kind(earlier: &Kind<'a>, later: &Kind<'a>) -> (Kind<'a>, Kind<'a>) {
        // An issue missing from a list that is not complete may exist.
        let known = |others: &Kind<'a>, issues: &Kind<'a>| {
            if others.unlisted == 0 {
                Self::missing_in(&others.listed, &issues.listed)
            } else {
                Vec::new()
            }
        };
        let (new, solved) = (known(earlier, later), known(later, earlier));
        // Whatever is new or solved, before + new = after + solved.
        let balance =
            (earlier.total() + new.len()).max(later.total() + solved.len());
        (
            Kind {
                unlisted: balance - earlier.total() - new.len(),
                listed:   new,
            },
            Kind {
                unlisted: balance - later.total() - solved.len(),
                listed:   solved,
            },
        )
    }

    /// The members of `issues` that `others` has no counterpart for.
    fn missing_in(
        others: &[&'a Diagnostic],
        issues: &[&'a Diagnostic],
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
            .copied()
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
        for (title, kinds) in [("New", &self.new), ("Solved", &self.solved)] {
            if !kinds.0.is_empty() {
                let listed = ListedIssues {
                    listing,
                    kinds: kinds.clone(),
                    failing,
                    of: Issues::Changed,
                };
                // Writing to a string does not fail.
                let _ = write!(text, "{title}:\n{listed}");
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::{
            build_policy::BuildPolicy,
            diagnostics::SourceLocation,
            issue_budget::IssueShortlist,
        },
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
        assert_eq!(listed.hint(), "; --verbose lists every issue");
        assert_eq!(
            listed.to_string(),
            "error: broken: 12 issues, for example\n  quay.md:1: berth 1\n  \
             quay.md:2: berth 2\n  quay.md:3: berth 3\nerror: cut: quay.md:7: \
             berth 7\nwarning: no-page: 5 issues, for example\n  quay.md:1: \
             berth 1\n  quay.md:2: berth 2\n  quay.md:3: berth 3\ninfo: \
             no-label: 2,048 issues, for example\n  quay.md:1: berth 1\n"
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
        assert_eq!(all.hint(), "");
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

    /// `count` issues of one kind, from the line `first`, as a report lists
    /// them.
    fn reported(first: u32, count: u32) -> Vec<Diagnostic> {
        IssueShortlist::fit(
            (first..first + count)
                .map(|line| {
                    let message = format!("crane {line}");
                    Diagnostic::new(Severity::Info, "no-label", message, "")
                })
                .collect(),
            "",
        )
    }

    #[test]
    fn issues_the_report_only_counts_are_counted_one_by_one() {
        let issues = reported(0, 3412);
        assert_eq!(issues.len(), 1024);
        let listed = IssueListing::Summary.of(&issues, None);
        assert_eq!(
            listed.to_string(),
            "info: no-label: 3,412 issues, 1,023 of them listed in the \
             report, for example\n  crane 0\n"
        );
        assert_eq!(
            listed.hint(),
            "; --verbose lists every issue in the report"
        );
        assert_eq!(
            BuildPolicy::Lenient.verdict(&issues).summary(None),
            "3,412 quality issue(s), 1,023 of them listed in the report"
        );
        let strict = BuildPolicy::Strict { threshold: Severity::Info };
        assert_eq!(
            listed_failure(&issues, strict),
            "strict build failed: 3,412 quality issue(s) at or above info: \
             3,412 no-label"
        );
        let all = IssueListing::All.of(&issues, None).to_string();
        assert_eq!(all.lines().count(), 1024);
        assert!(all.ends_with(
            "info: no-label: 2,389 further issues that the report does not \
             list\n"
        ));
    }

    fn listed_failure(issues: &[Diagnostic], policy: BuildPolicy) -> String {
        IssueListing::Summary
            .of(issues, policy.threshold())
            .ensure_passed(policy.verdict(issues))
            .unwrap_err()
            .to_string()
    }

    fn change(before: &[Diagnostic], after: &[Diagnostic]) -> String {
        IssueChange::between(before, after).text(IssueListing::Summary, None)
    }

    #[test]
    fn an_issue_that_enters_or_leaves_the_list_is_not_a_change() {
        // Two issues are solved at the start of the list, and two others are
        // listed in their place.
        assert_eq!(
            change(&reported(0, 2000), &reported(2, 1998)),
            "Solved:\ninfo: no-label: at least 2 issues\n"
        );
        assert_eq!(
            change(&reported(2, 1998), &reported(0, 2000)),
            "New:\ninfo: no-label: at least 2 issues\n"
        );
        // An error takes the place of the last listed issue.
        let before = reported(0, 1023);
        let mut after = before.clone();
        after.push(issue(Severity::Error, "broken", 1));
        after.push(Diagnostic::new(
            Severity::Info,
            "no-label",
            "crane x",
            "",
        ));
        let after = IssueShortlist::fit(after, "");
        assert_eq!(after.len(), 1025 - 1);
        assert_eq!(
            change(&before, &after),
            "New:\nerror: broken: quay.md:1: berth 1\ninfo: no-label: at \
             least 1 issue\n"
        );
    }

    #[test]
    fn what_a_complete_list_shows_is_known() {
        // The first ten remain; the report lists some of the new ones.
        let text = change(&reported(0, 10), &reported(0, 1500));
        assert_eq!(
            text,
            "New:\ninfo: no-label: at least 1,490 issues, for example\n  \
             crane 10\n"
        );
        let text = change(&reported(0, 1500), &reported(0, 10));
        assert!(
            text.starts_with("Solved:\ninfo: no-label: at least 1,490 issues"),
            "{text}"
        );
    }
}
