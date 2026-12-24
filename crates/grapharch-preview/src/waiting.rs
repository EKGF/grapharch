//! The page shown until a build completes: that the first build runs, or why
//! it failed and what happens next.
use {super::status::Progress, serde::Serialize};

/// What the page says about the build. An open page takes it from the event
/// stream, so it stays right when the server ends with the failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct WaitingText {
    heading: &'static str,
    detail:  &'static str,
}

impl WaitingText {
    /// The text at `progress`; `watching` when a changed source starts the
    /// next build.
    pub(crate) fn of(progress: &Progress, watching: bool) -> Self {
        match (progress, watching) {
            (Progress::Failed(_), true) => {
                Self {
                    heading: "The build failed",
                    detail:  "There is no website to show yet. GraphArch \
                              builds it again when a source file changes, and \
                              this page then opens it.",
                }
            },
            (Progress::Failed(_), false) => {
                Self {
                    heading: "The build failed",
                    detail:  "There is no website to show, and grapharch \
                              serve has stopped. Correct the problem and \
                              start it again.",
                }
            },
            (Progress::Building | Progress::Ready, _) => {
                Self {
                    heading: "Building the website…",
                    detail:  "This page opens the website when it is ready.",
                }
            },
        }
    }

    /// The page, with the `message` of a failed build.
    pub(crate) fn page(self, message: Option<&str>) -> Vec<u8> {
        let Self { heading, detail } = self;
        let (hidden, message) = match message {
            Some(message) => ("", Self::escaped(message)),
            None => (" hidden", String::new()),
        };
        format!(
            "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta \
             name=\"viewport\" content=\"width=device-width\"><meta \
             name=\"color-scheme\" content=\"light dark\"><title>{heading} · \
             GraphArch</title><body style=\"font:16px/1.5 \
             system-ui;margin:3rem auto;max-width:56rem;padding:0 \
             1.5rem\"><main data-grapharch-waiting \
             role=\"status\"><h1>{heading}</h1><p>{detail}</p><pre \
             style=\"white-space:pre-wrap;overflow-wrap:anywhere;padding:1rem;\
             border-left:4px solid #c62828;background:#8881;font:14px/1.5 \
             ui-monospace,monospace\"{hidden}>{message}</pre></main></body></\
             html>"
        )
        .into_bytes()
    }

    fn escaped(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed() -> Progress { Progress::Failed("no <berth> & quay".into()) }

    fn page(progress: &Progress, watching: bool) -> String {
        let message = match progress {
            Progress::Failed(message) => Some(&**message),
            _ => None,
        };
        String::from_utf8(WaitingText::of(progress, watching).page(message))
            .unwrap()
    }

    #[test]
    fn a_failed_first_build_is_not_shown_as_building() {
        let page = page(&failed(), true);
        assert!(
            page.contains("<h1>The build failed</h1>"),
            "{page}"
        );
        assert!(
            page.contains("no &lt;berth&gt; &amp; quay"),
            "{page}"
        );
        assert!(
            page.contains("when a source file changes"),
            "{page}"
        );
        assert!(!page.contains("Building"), "{page}");
        assert!(!page.contains("last good version"), "{page}");
    }

    #[test]
    fn without_watching_no_further_build_is_promised() {
        let page = page(&failed(), false);
        assert!(page.contains("has stopped"), "{page}");
        assert!(
            !page.contains("when a source file changes"),
            "{page}"
        );
    }

    #[test]
    fn the_first_build_shows_no_error() {
        let page = page(&Progress::Building, true);
        assert!(page.contains("Building the website…"), "{page}");
        assert!(page.contains(" hidden></pre>"), "{page}");
    }
}
