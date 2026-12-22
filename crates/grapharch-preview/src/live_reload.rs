//! The script that reloads open pages. It is added to a page as it is
//! served, so the generated files stay those of `grapharch build`.

const SCRIPT: &str = include_str!("live_reload.js");
const BODY_END: &[u8] = b"</body>";

/// The live reload script for pages of one site version.
pub(crate) struct LiveReload {
    version: String,
}

impl LiveReload {
    /// The path of the event stream; no generated page has a hidden route.
    pub(crate) const EVENTS: &'static str = "/.grapharch/events";

    pub(crate) fn new(version: String) -> Self { Self { version } }

    fn element(&self) -> String {
        format!(
            "<script data-grapharch-version=\"{}\" \
             data-grapharch-events=\"{}\">{SCRIPT}</script>",
            self.version,
            Self::EVENTS
        )
    }

    /// `page` with the script at the end of its body, or at its end when it
    /// leaves the body open.
    pub(crate) fn inject(&self, mut page: Vec<u8>) -> Vec<u8> {
        let at = page
            .windows(BODY_END.len())
            .rposition(|window| window.eq_ignore_ascii_case(BODY_END))
            .unwrap_or(page.len());
        page.splice(at..at, self.element().into_bytes());
        page
    }

    /// The page shown until the first build completes.
    pub(crate) fn waiting(&self) -> Vec<u8> {
        self.inject(
            b"<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>\
              GraphArch</title><body style=\"font:16px/1.5 system-ui;margin:\
              3rem\"><h1>Building the website\xe2\x80\xa6</h1><p>This page \
              opens the website when it is ready.</p></body></html>"
                .to_vec(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn injected(page: &str) -> String {
        let page = LiveReload::new("s-1".into()).inject(page.into());
        String::from_utf8(page).unwrap()
    }

    #[test]
    fn the_script_ends_the_last_body() {
        let page = injected("<body><pre>&lt;/body></pre>x</BODY></html>");
        let (before, after) = page.split_once("<script").unwrap();
        assert_eq!(before, "<body><pre>&lt;/body></pre>x");
        assert!(after.contains("data-grapharch-version=\"s-1\""));
        assert!(after.ends_with("</script></BODY></html>"));
    }

    #[test]
    fn a_page_without_a_body_end_gets_the_script_at_its_end() {
        assert!(injected("<h1>Page not found</h1>").ends_with("</script>"));
    }
}
