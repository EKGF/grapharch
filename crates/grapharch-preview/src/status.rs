//! What the preview shows now: the last complete site and what the builder
//! is doing.
use {
    super::{generation::Generation, waiting::WaitingText},
    serde::Serialize,
    std::sync::Arc,
};

/// What the builder is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Building,
    Ready,
    /// The last build failed; the previous site, if any, is still served.
    Failed(Arc<str>),
}

/// The site being served and the state of its replacement.
#[derive(Clone)]
pub(crate) struct Status {
    pub(crate) site:     Option<Arc<Generation>>,
    pub(crate) progress: Progress,
    /// Whether a changed source starts the next build.
    pub(crate) watching: bool,
}

impl Status {
    /// The first build runs; `site` is what an earlier run left.
    pub(crate) fn starting(
        site: Option<Arc<Generation>>,
        watching: bool,
    ) -> Self {
        Self { site, progress: Progress::Building, watching }
    }

    /// What the page says while no build has completed.
    pub(crate) fn waiting(&self) -> Option<WaitingText> {
        self.site
            .is_none()
            .then(|| WaitingText::of(&self.progress, self.watching))
    }

    /// Why the last build failed, if it did.
    pub(crate) fn failure(&self) -> Option<&str> {
        match &self.progress {
            Progress::Failed(message) => Some(message),
            Progress::Building | Progress::Ready => None,
        }
    }

    /// What an open page needs to know, where `session` tells this server
    /// from an earlier one on the same port.
    pub(crate) fn event(&self, session: &str) -> StatusEvent {
        StatusEvent {
            version: self.version(session),
            state:   match self.progress {
                Progress::Building => "building",
                Progress::Ready => "ready",
                Progress::Failed(_) => "failed",
            },
            message: self.failure().map(str::to_owned),
            waiting: self.waiting(),
        }
    }

    /// The version of the served site.
    pub(crate) fn version(&self, session: &str) -> String {
        let number = self.site.as_ref().map_or(0, |site| site.number());
        format!("{session}-{number}")
    }
}

/// One message to the open pages.
#[derive(Debug, Serialize)]
pub(crate) struct StatusEvent {
    version: String,
    state:   &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    /// Present until a build completes.
    #[serde(skip_serializing_if = "Option::is_none")]
    waiting: Option<WaitingText>,
}
