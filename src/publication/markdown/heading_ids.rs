//! Source-specific heading slugs shared by collection and website rendering.
use {
    crate::publication::collect::page::slug,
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
pub(crate) enum HeadingRule {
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

#[derive(Default)]
pub(crate) struct HeadingIds {
    // bounded: one entry per heading of a capped website page.
    used: HashMap<String, usize>,
}

impl HeadingIds {
    /// The next unique anchor for a heading whose text is `title`. Leading and
    /// trailing whitespace is not title text: a heading badge leaves only a
    /// separating space before the title.
    pub(crate) fn next(&mut self, title: &str, rule: HeadingRule) -> String {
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
    use super::{HeadingIds, HeadingRule};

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
