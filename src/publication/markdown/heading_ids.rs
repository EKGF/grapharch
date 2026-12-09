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
    pub(crate) fn next(&mut self, title: &str, rule: HeadingRule) -> String {
        let base = rule.base(title);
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
