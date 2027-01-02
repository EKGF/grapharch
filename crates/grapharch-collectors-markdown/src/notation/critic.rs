//! CriticMarkup: `{++added++}`, `{--removed--}`, `{~~old~>new~~}`,
//! `{==marked==}` and `{>>a remark<<}`.
use {
    super::{page::Edit, prose::Prose},
    grapharch_core::markdown::elements::Element,
    regex::Regex,
    std::sync::LazyLock,
};

/// A replacement that Markdown reads as plain text.
static REPLACEMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\{~~)[^{}~]+(~>)[^{}~]+(~~\})").expect("valid pattern")
});

pub(super) struct Critic;

impl Critic {
    const SIGNS: [(&str, &str, Element); 4] = [
        ("{++", "++}", Element::Added),
        ("{--", "--}", Element::Removed),
        ("{==", "==}", Element::Marked),
        ("{>>", "<<}", Element::Remark),
    ];

    pub(super) fn edits(prose: &Prose<'_>) -> Vec<Edit> {
        let mut edits = Self::replacements(prose);
        for (open, close, element) in Self::SIGNS {
            let element = element.markdown("|");
            let Some((tag, end)) = element.split_once('|') else {
                continue;
            };
            // Where one starts, with what is around it.
            let mut opened: Option<(usize, usize, usize)> = None;
            for run in &prose.runs {
                let text = prose.text(run);
                let mut from = 0;
                loop {
                    let sign = if opened.is_some() { close } else { open };
                    let Some(at) = text[from..].find(sign) else {
                        break;
                    };
                    let start = run.range.start + from + at;
                    from += at + sign.len();
                    match opened {
                        None => {
                            // `{{--` starts a comment of a template.
                            if !matches!(prose.before(start), Some('{' | '\\'))
                            {
                                opened = Some((start, run.leaf, run.inside));
                            }
                        },
                        Some((first, leaf, inside)) => {
                            opened = None;
                            if (leaf, inside) == (run.leaf, run.inside) &&
                                start > first + open.len() &&
                                prose.after(start + close.len()) != Some('}')
                            {
                                edits.push(Edit::new(
                                    first..first + open.len(),
                                    tag,
                                ));
                                edits.push(Edit::new(
                                    start..start + close.len(),
                                    end,
                                ));
                            }
                        },
                    }
                }
                if opened.is_some_and(|(_, leaf, _)| leaf != run.leaf) {
                    opened = None;
                }
            }
        }
        edits.sort_by_key(|edit| edit.range.start);
        edits
    }

    /// `{~~old~>new~~}`, which Markdown can read as text that is struck
    /// through.
    fn replacements(prose: &Prose<'_>) -> Vec<Edit> {
        let mut edits = Vec::new(); // bounded: one page.
        for range in &prose.removed {
            if prose.before(range.start) != Some('{') ||
                prose.after(range.end) != Some('}') ||
                range.len() < 6
            {
                continue;
            }
            let inner = range.start + 2..range.end - 2;
            let Some(at) = prose.source[inner.clone()].find("~>") else {
                continue;
            };
            let middle = inner.start + at;
            if !prose.runs.iter().any(|run| {
                run.range.start <= middle && middle + 2 <= run.range.end
            }) {
                continue;
            }
            edits.extend([
                Edit::new(range.start - 1..inner.start, "<del>"),
                Edit::new(middle..middle + 2, "</del><ins>"),
                Edit::new(inner.end..range.end + 1, "</ins>"),
            ]);
        }
        for run in &prose.runs {
            for found in REPLACEMENT.captures_iter(prose.text(run)) {
                let Some(whole) = found.get(0) else {
                    continue;
                };
                let start = run.range.start;
                if matches!(
                    prose.before(start + whole.start()),
                    Some('{' | '\\')
                ) || prose.after(start + whole.end()) == Some('}')
                {
                    continue;
                }
                for (sign, tag) in
                    [(1, "<del>"), (2, "</del><ins>"), (3, "</ins>")]
                {
                    if let Some(sign) = found.get(sign) {
                        edits.push(Edit::new(
                            start + sign.start()..start + sign.end(),
                            tag,
                        ));
                    }
                }
            }
        }
        edits
    }
}
