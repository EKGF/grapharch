//! Keeping the Markdown of one page within what a page can hold.
use grapharch_core::FRAGMENT_BYTES;

/// Room for the sentence that says the page was cut.
const REMARK: usize = 256;

/// The Markdown of one page.
pub(super) struct PageText {
    pub(super) text: String,
    /// Whether the end was left out.
    pub(super) cut:  bool,
}

impl PageText {
    /// `text`, without its last lines when it is longer than a page can be.
    pub(super) fn new(text: String) -> Self {
        Self::within(text, FRAGMENT_BYTES)
    }

    fn within(mut text: String, most: usize) -> Self {
        if text.len() <= most {
            return Self { text, cut: false }
        }
        let mut end = 0; // The last line end outside a code block.
        let mut read = 0;
        let mut fence: Option<&str> = None;
        for line in text.split_inclusive('\n') {
            read += line.len();
            if read + REMARK > most {
                break;
            }
            let start = line.trim_start();
            let ticks = start.len() - start.trim_start_matches('`').len();
            match fence {
                Some(open) if start.trim_end() == open => fence = None,
                None if ticks >= 3 => fence = Some(&start[..ticks]),
                _ => {},
            }
            if fence.is_none() {
                end = read;
            }
        }
        text.truncate(end);
        text.push_str("\n\nThe rest does not fit on this page.\n");
        Self { text, cut: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_is_too_long_ends_after_a_line_outside_code() {
        let short = PageText::within("- one\n".into(), 6);
        assert!(!short.cut);
        assert_eq!(short.text, "- one\n");

        let list = "- one\n".repeat(100);
        let long = PageText::within(list, REMARK + 13);
        assert!(long.cut);
        assert_eq!(
            long.text,
            "- one\n- one\n\n\nThe rest does not fit on this page.\n"
        );

        let code = format!("Before\n\n````text\n```\n{}", "é\n".repeat(300));
        let long = PageText::within(code, REMARK + 100);
        assert_eq!(
            long.text,
            "Before\n\n\n\nThe rest does not fit on this page.\n"
        );
    }
}
