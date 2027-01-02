//! `<details>` with a `<summary>`: a part of a page that its reader opens.
use {
    super::page::Edit,
    grapharch_core::content_blocks::{Boundary, Fragments},
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    regex::Regex,
    std::sync::LazyLock,
};

/// The start of a part with its summary, or the end of one.
static TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)<details(\s[^<>]*)?>\s*<summary(?:\s[^<>]*)?>(.*?)</summary\s*>|<details(?:\s[^<>]*)?>|</details\s*>",
    )
    .expect("valid pattern")
});
/// Any tag, in a summary.
static MARKUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<[^<>]*>").expect("valid pattern"));

/// The longest summary, in bytes.
const LONGEST: usize = 512;

/// `body` with these parts as groups. When one of them is not whole, `body`
/// stays as it is: its tags are not shown, and its text is.
pub(super) fn normalize(body: &str) -> String {
    if !body.contains("<details") && !body.contains("<DETAILS") {
        return body.to_owned();
    }
    let Some(edits) = edits(body) else {
        return body.to_owned();
    };
    let result = Edit::apply(body, edits);
    if Fragments::read(&result).is_ok() {
        result
    } else {
        body.to_owned()
    }
}

fn edits(body: &str) -> Option<Vec<Edit>> {
    let mut edits = Vec::new(); // bounded: one page.
    let (mut depth, mut open) = (0usize, 0usize);
    for (event, range) in
        Parser::new_ext(body, grapharch_core::markdown::options())
            .into_offset_iter()
    {
        match event {
            Event::Start(Tag::HtmlBlock) => {
                for found in TAG.captures_iter(&body[range.clone()]) {
                    let whole = found.get(0)?;
                    if depth != 0 {
                        return None;
                    }
                    let place =
                        range.start + whole.start()..range.start + whole.end();
                    let boundary = match found.get(2) {
                        Some(summary) => {
                            open += 1;
                            Boundary::Admonition {
                                category:    "details".to_owned(),
                                title:       title(summary.as_str())?,
                                collapsible: true,
                                expanded:    found.get(1).is_some_and(
                                    |attributes| {
                                        attributes
                                            .as_str()
                                            .split_whitespace()
                                            .any(|word| {
                                                word.eq_ignore_ascii_case(
                                                    "open",
                                                ) || word.starts_with("open=")
                                            })
                                    },
                                ),
                            }
                        },
                        None if whole.as_str().starts_with("</") => {
                            open = open.checked_sub(1)?;
                            Boundary::End
                        },
                        // Without a summary there is nothing to open.
                        None => return None,
                    };
                    edits.push(Edit::new(
                        place,
                        format!("\n{}", boundary.markdown().ok()?),
                    ));
                }
                depth += 1;
            },
            Event::Start(_) => depth += 1,
            Event::End(TagEnd::HtmlBlock) | Event::End(_) => {
                depth = depth.saturating_sub(1);
            },
            _ => {},
        }
    }
    (open == 0).then_some(edits)
}

/// The words of a summary, without markup.
fn title(summary: &str) -> Option<String> {
    let plain = MARKUP.replace_all(summary, "");
    let words = super::headings::words(
        &plain.split_whitespace().collect::<Vec<_>>().join(" "),
    );
    let words = words.trim();
    (!words.is_empty() && words.len() <= LONGEST).then(|| words.to_owned())
}
