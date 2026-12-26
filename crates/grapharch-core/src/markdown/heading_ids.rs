//! Source-specific heading slugs shared by collection and website rendering.
use {
    crate::page::slug,
    regex::Regex,
    std::{collections::HashMap, sync::LazyLock},
};

// Categories removed by github-slugger, excluding alphabetic characters,
// ASCII space and ASCII hyphen.
static GITHUB_REMOVED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"[\p{No}\p{Pe}\p{Pf}\p{Pi}\p{Ps}\p{Po}\p{Pd}\p{S}\p{Cc}\p{Co}\p{Cf}\p{Cn}\p{Z}--[\p{Alphabetic} \x2D]]",
    )
    .expect("valid GitHub heading character classes")
});

/// Select the heading syntax of a publication's source.
#[derive(Clone, Copy)]
pub enum HeadingRule {
    Github,
    Collapsed,
}

impl HeadingRule {
    fn base(&self, title: &str) -> String {
        match self {
            Self::Github => {
                GITHUB_REMOVED
                    .replace_all(&title.to_lowercase(), "")
                    .replace(' ', "-")
            },
            Self::Collapsed => slug(title),
        }
    }
}

/// The letters and digits of an anchor, in lower case. Tools that build pages
/// from MDX agree on these for one heading. They differ in whether an
/// underscore is kept, and in the hyphens that spaces and signs leave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnchorLetters(String);

impl AnchorLetters {
    pub fn of(anchor: &str) -> Self {
        Self(
            anchor
                .chars()
                .filter(|letter| letter.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect(),
        )
    }

    /// The only one of `anchors` with these letters and digits.
    pub fn only<'a>(
        &self,
        anchors: impl IntoIterator<Item = &'a String>,
    ) -> Option<&'a str> {
        if self.0.is_empty() {
            return None;
        }
        let mut found = anchors
            .into_iter()
            .filter(|anchor| Self::of(anchor) == *self);
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }
}

#[derive(Default)]
pub struct HeadingIds {
    // bounded: one entry per heading of a capped website page.
    used: HashMap<String, usize>,
}

impl HeadingIds {
    /// The next unique anchor for a heading whose text is `title`. Leading and
    /// trailing whitespace is not title text: a heading badge leaves only a
    /// separating space before the title.
    pub fn next(&mut self, title: &str, rule: HeadingRule) -> String {
        let base = rule.base(title.trim());
        let mut anchor = base.clone();
        while self.used.contains_key(&anchor) {
            let count = self.used.get_mut(&base).expect("base occupied");
            *count += 1;
            anchor = format!("{base}-{count}");
        }
        self.used.insert(anchor.clone(), 0);
        anchor
    }
}

#[cfg(test)]
mod tests {
    use super::{AnchorLetters, HeadingIds, HeadingRule};

    #[test]
    fn an_anchor_is_found_by_its_letters_when_only_one_has_them() {
        let anchors =
            ["b-1--berth_plan", "b-2--quay-️", "tide-1", "tide1", "b-1"]
                .map(str::to_owned);
        let found = |asked: &str| AnchorLetters::of(asked).only(&anchors);
        assert_eq!(found("b-1--berthplan"), Some("b-1--berth_plan"));
        assert_eq!(found("b-1-berth-plan-"), Some("b-1--berth_plan"));
        assert_eq!(found("B-2----Quay-"), Some("b-2--quay-️"));
        assert_eq!(
            found("tide--1"),
            None,
            "two anchors have these letters"
        );
        assert_eq!(found("b-1--berth"), None);
        assert_eq!(found("---"), None);
    }

    #[test]
    fn a_heading_badge_is_not_part_of_its_anchor() {
        // A badge renders before the title and leaves only a separating space
        // in the heading's text; the anchor is the title's.
        for rule in [HeadingRule::Github, HeadingRule::Collapsed] {
            let mut ids = HeadingIds::default();
            assert_eq!(ids.next(" Detail", rule), "detail");
            assert_eq!(ids.next("Detail", rule), "detail-1");
        }
    }
}
