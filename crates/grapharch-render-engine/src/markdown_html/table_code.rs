//! Short code in table cells. A narrow column would break `el-7` at its
//! hyphen; the class of the code tells the stylesheet from which width of
//! the page it stays whole.
use pulldown_cmark::{Event, Tag, TagEnd};

/// Up to this many characters, code stays whole on a phone too. With ten,
/// many tables would be wider than a narrow phone.
const PHONE_CHARACTERS: usize = 8;
/// Up to this many characters, code stays whole on wider pages, as in the
/// tables of a PDF document.
const PAGE_CHARACTERS: usize = 24;

/// Code that stays on one line in a table cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WholeCode {
    /// At each width.
    Phone,
    /// Where the page is wider than a phone.
    Page,
}

impl WholeCode {
    /// `None` for code that may break: it has several words or is long.
    fn of(code: &str) -> Option<Self> {
        if code.contains(char::is_whitespace) {
            return None;
        }
        match code.chars().count() {
            0 => None,
            1..=PHONE_CHARACTERS => Some(Self::Phone),
            count if count <= PAGE_CHARACTERS => Some(Self::Page),
            _ => None,
        }
    }

    const fn class(self) -> &'static str {
        match self {
            Self::Phone => "ga-whole-code",
            Self::Page => "ga-whole-code-page",
        }
    }

    fn html(self, code: &str) -> String {
        format!(
            "<code class=\"{}\">{}</code>",
            self.class(),
            crate::markup::html_escape(code)
        )
    }
}

/// Mark the short code in the rows of the tables in `events`, not in their
/// headings.
pub(super) fn events(events: &mut [Event<'_>]) {
    let mut in_row = false;
    for event in events {
        match event {
            Event::Start(Tag::TableRow) => in_row = true,
            Event::End(TagEnd::TableRow) => in_row = false,
            Event::Code(code) if in_row => {
                if let Some(whole) = WholeCode::of(code) {
                    *event = Event::InlineHtml(whole.html(code).into());
                }
            },
            _ => {},
        }
    }
}

#[cfg(test)]
mod tests {
    use pulldown_cmark::{Parser, html};

    fn page(source: &str) -> String {
        let mut output = String::new();
        html::push_html(
            &mut output,
            super::super::events(Parser::new_ext(
                source,
                grapharch_core::markdown::options(),
            ))
            .expect("valid Markdown"),
        );
        output
    }

    #[test]
    fn code_in_a_row_says_from_which_width_it_stays_whole() {
        for (code, expected) in [
            (
                "el-7",
                "<code class=\"ga-whole-code\">el-7</code>",
            ),
            (
                "kite-red",
                "<code class=\"ga-whole-code\">kite-red</code>",
            ),
            (
                "kite-blue",
                "<code class=\"ga-whole-code-page\">kite-blue</code>",
            ),
            (
                "abcdefghijk-mnopqrstuvwx",
                "<code class=\"ga-whole-code-page\">abcdefghijk-mnopqrstuvwx</\
                 code>",
            ),
            (
                "abcdefghijk-mnopqrstuvwxy",
                "<code>abcdefghijk-mnopqrstuvwxy</code>",
            ),
            ("fly it", "<code>fly it</code>"),
            (
                "<a-b>",
                "<code class=\"ga-whole-code\">&lt;a-b&gt;</code>",
            ),
        ] {
            let html = page(&format!(
                "| Kite |\n| --- |\n| [`{code}`](#a) |\n"
            ));
            assert!(html.contains(expected), "{html}");
        }
    }

    #[test]
    fn code_elsewhere_is_unchanged() {
        let html = page("Fly `el-7`.\n\n| `el-7` |\n| --- |\n| a |\n");
        assert_eq!(
            html.matches("<code>el-7</code>").count(),
            2,
            "{html}"
        );
    }

    #[test]
    fn the_stylesheet_keeps_marked_code_whole() {
        let css = crate::shared_assets::INLINE_CODE_CSS;
        assert!(css.contains("td .ga-whole-code{white-space:nowrap}"));
        assert!(css.contains(
            "@media(min-width:760px){td \
             .ga-whole-code-page{white-space:nowrap}}"
        ));
    }
}
