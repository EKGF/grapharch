//! `H~2~O` and `x^2^`: a short word directly after a letter, a digit or a
//! closing parenthesis.
use {
    super::{page::Edit, prose::Prose},
    grapharch_core::markdown::elements::Element,
};

pub(super) struct Scripts;

impl Scripts {
    /// The longest word below or above the line.
    const LONGEST: usize = 10;

    pub(super) fn edits(prose: &Prose<'_>) -> Vec<Edit> {
        let mut edits = Vec::new(); // bounded: one page.
        for run in &prose.runs {
            let text = prose.text(run);
            let mut from = 0;
            while let Some(found) = text[from..].find(['~', '^']) {
                let at = from + found;
                let start = run.range.start + at;
                from = at + 1;
                let sign = if text[at..].starts_with('~') {
                    '~'
                } else {
                    '^'
                };
                let Some(length) = text[from..].find(sign) else {
                    continue;
                };
                let word = &text[from..from + length];
                let after = prose.after(start + 2 + length);
                if !Self::is_word(word) ||
                    !prose
                        .before(start)
                        .is_some_and(|ch| ch.is_alphanumeric() || ch == ')') ||
                    !Self::ends(sign, word, after)
                {
                    continue;
                }
                let element = if sign == '~' {
                    Element::Subscript
                } else {
                    Element::Superscript
                };
                edits.push(Edit::new(
                    start..start + 2 + length,
                    element.markdown(word),
                ));
                from += length + 1;
            }
        }
        edits
    }

    fn is_word(word: &str) -> bool {
        (1..=Self::LONGEST).contains(&word.len()) &&
            word.bytes().any(|byte| byte.is_ascii_alphanumeric()) &&
            word.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-')
            })
    }

    /// Only the number in a formula such as `H~2~O` has a letter after it.
    /// Another word with more after it is part of a name or a sum, such as
    /// `2^10^3` or `a~b~c`.
    fn ends(sign: char, word: &str, after: Option<char>) -> bool {
        match after {
            Some(ch) if ch == sign => false,
            Some(ch) if ch.is_alphabetic() => {
                sign == '~' && word.bytes().all(|byte| byte.is_ascii_digit())
            },
            Some(ch) => !ch.is_alphanumeric(),
            None => true,
        }
    }
}
