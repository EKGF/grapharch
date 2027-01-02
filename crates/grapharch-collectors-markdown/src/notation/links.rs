//! Bare addresses in prose, by GitHub's rules.
use {
    super::{page::Edit, prose::Prose},
    std::ops::Range,
};

pub(super) struct BareLinks;

impl BareLinks {
    pub(super) fn edits(prose: &Prose<'_>) -> Vec<Edit> {
        let mut edits = Vec::new(); // bounded: one page.
        for run in &prose.runs {
            let text = prose.text(run);
            let mut from = 0;
            while let Some((range, link)) =
                Self::next(prose, run.range.start, text, from)
            {
                from = range.end;
                if let Some(link) = link {
                    edits.push(Edit::new(
                        run.range.start + range.start..
                            run.range.start + range.end,
                        link,
                    ));
                }
            }
        }
        edits
    }

    /// The next place in `text` that can be an address, with the link that
    /// it is.
    fn next(
        prose: &Prose<'_>,
        offset: usize,
        text: &str,
        from: usize,
    ) -> Option<(Range<usize>, Option<String>)> {
        let found = ["https://", "http://", "www.", "@"]
            .into_iter()
            .filter_map(|sign| {
                text[from..].find(sign).map(|at| (from + at, sign))
            })
            .min_by_key(|(at, _)| *at);
        let (at, sign) = found?;
        if sign == "@" {
            let mail = Self::mail(text, from, at);
            return Some(match mail {
                Some(range) => {
                    let written = &text[range.clone()];
                    let link =
                        Self::may_start(prose.before(offset + range.start))
                            .then(|| {
                                format!(
                                    "[{}](mailto:{written})",
                                    written.replace('_', "\\_")
                                )
                            });
                    (range, link)
                },
                None => (at..at + 1, None),
            });
        }
        let marked = text[..at].ends_with("==");
        let end = at + Self::length(&text[at..], marked);
        let skipped = at..end.max(at + sign.len());
        let cut = offset + end;
        let whole = cut < offset + text.len() ||
            prose.after(cut).is_none_or(|ch| {
                ch.is_whitespace() || matches!(ch, '*' | '_' | '|' | '<')
            });
        if !whole || !Self::may_start(prose.before(offset + at)) {
            return Some((skipped, None));
        }
        let written = &text[at..end];
        let address = if sign == "www." {
            format!("https://{written}")
        } else {
            written.to_owned()
        };
        // `{id}` is a place to fill in, and `&amp;` a character to read.
        let is_plain = !written
            .contains(['{', '}', '|', '\\', '^', '…', '`', '$', '*', '[', ']']) &&
            !(written.contains('&') && written.contains(';'));
        let has_host = url::Url::parse(&address).is_ok_and(|url| {
            url.host_str().is_some_and(|host| {
                host.contains('.') &&
                    host.split('.').all(|label| !label.is_empty())
            })
        });
        let link = (is_plain && has_host).then(|| {
            if sign == "www." {
                format!("[{}]({address})", written.replace('_', "\\_"))
            } else {
                format!("<{written}>")
            }
        });
        Some((skipped, link))
    }

    /// GitHub reads an address at the start of a line, and after white space
    /// or one of these signs.
    fn may_start(before: Option<char>) -> bool {
        before.is_none_or(|ch| {
            ch.is_whitespace() ||
                matches!(ch, '*' | '_' | '~' | '(' | '|' | '=')
        })
    }

    /// The length of the address that `text` starts with, without the signs
    /// that end a sentence.
    fn length(text: &str, marked: bool) -> usize {
        let mut end = text
            .find(|ch: char| {
                ch.is_whitespace() || matches!(ch, '<' | '>' | '"')
            })
            .unwrap_or(text.len());
        while let Some(last) = text[..end].chars().next_back() {
            let address = &text[..end];
            let unbalanced = last == ')' &&
                address.matches('(').count() < address.matches(')').count();
            if marked && address.ends_with("==") {
                end -= 2;
            } else if unbalanced ||
                matches!(
                    last,
                    '.' | ',' |
                        ':' |
                        ';' |
                        '!' |
                        '?' |
                        '\'' |
                        '*' |
                        '_' |
                        '~' |
                        '”' |
                        '’' |
                        '|'
                )
            {
                end -= last.len_utf8();
            } else {
                break;
            }
        }
        end
    }

    /// The e-mail address around the sign at `at`.
    fn mail(text: &str, from: usize, at: usize) -> Option<Range<usize>> {
        let start = text[from..at]
            .char_indices()
            .rev()
            .take_while(|(_, ch)| {
                ch.is_ascii_alphanumeric() ||
                    matches!(ch, '.' | '_' | '+' | '-')
            })
            .last()
            .map(|(index, _)| from + index)?;
        let mut end = at + 1;
        end += text[end..]
            .find(|ch: char| {
                !ch.is_ascii_alphanumeric() && ch != '.' && ch != '-'
            })
            .unwrap_or(text.len() - end);
        while text[..end].ends_with(['.', '-']) {
            end -= 1;
        }
        let host = text.get(at + 1..end)?;
        let last = host.rsplit('.').next()?;
        // `git@example.org:project` is the address of a repository.
        (!text[start..at].starts_with('.') &&
            host.contains('.') &&
            host.split('.').all(|label| !label.is_empty()) &&
            last.len() >= 2 &&
            last.bytes().all(|byte| byte.is_ascii_alphabetic()) &&
            !text[end..].starts_with([':', '/', '_', '@']))
        .then_some(start..end)
    }
}
