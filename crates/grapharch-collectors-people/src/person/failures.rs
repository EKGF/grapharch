//! The requests of one build that a person service did not answer, reported as
//! one issue per service.
use {
    anyhow::{Error, Result},
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity},
        network::NetworkError,
        writer::ContributionStream,
    },
    oxrdf::NamedNode,
    std::{
        collections::BTreeMap,
        sync::{Arc, Mutex, PoisonError},
    },
};

/// Stable diagnostic code of a person service that did not answer.
pub const PERSON_SERVICE_UNAVAILABLE: &str = "person-service-unavailable";

/// The unanswered requests of one configured collector use.
#[derive(Clone)]
pub(super) struct Failures(Arc<Shared>);

struct Shared {
    project:   String,
    processor: NamedNode,
    /// The configured base URL of the service.
    service:   String,
    // bounded: one per request, itself bounded by the collectors.
    requests:  Mutex<BTreeMap<String, Unanswered>>,
}

struct Unanswered {
    reason: Reason,
    kept:   bool,
}

/// Why a request brought no answer; the first applies to the whole service.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Reason {
    RateLimited(String),
    Offline,
    Other(String),
}

impl Failures {
    pub(super) fn of(
        project: &str,
        processor: &NamedNode,
        service: &str,
    ) -> Self {
        Self(Arc::new(Shared {
            project:   project.to_owned(),
            processor: processor.clone(),
            service:   service.to_owned(),
            requests:  Mutex::default(),
        }))
    }

    /// Record that `url` was not answered, and whether an earlier answer is
    /// used instead.
    pub(super) fn record(&self, url: &url::Url, error: Error, kept: bool) {
        let reason = match NetworkError::of(&error) {
            Some(NetworkError::Offline(_)) => Reason::Offline,
            Some(limit @ NetworkError::RateLimited { .. }) => {
                Reason::RateLimited(limit.to_string())
            },
            _ => Reason::Other(format!("{error:#}")),
        };
        self.0
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(url.to_string(), Unanswered { reason, kept });
    }

    /// The issue of this service, when there is one. An offline build that
    /// has every answer from earlier has none.
    fn issue(&self) -> Option<Diagnostic> {
        let requests = self
            .0
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let missing = requests.values().filter(|one| !one.kept).count();
        let reason = requests
            .values()
            .filter(|one| !one.kept || one.reason != Reason::Offline)
            .map(|one| one.reason.clone())
            .min()?;
        let (why, fix) = match &reason {
            Reason::RateLimited(limit) => {
                (
                    limit.clone(),
                    "Build again after the limit resets. For GitHub, set \
                     GITHUB_TOKEN: a token raises the limit",
                )
            },
            Reason::Offline => {
                (
                    "an offline build does not ask, and no earlier build kept \
                     the answers"
                        .to_owned(),
                    "Build once without --offline to keep the answers",
                )
            },
            Reason::Other(error) => {
                (
                    error.clone(),
                    "Check that the service is reachable, then build again",
                )
            },
        };
        let kept = requests.len() - missing;
        Some(
            Diagnostic::new(
                Severity::Error,
                PERSON_SERVICE_UNAVAILABLE,
                format!(
                    "{} did not answer about people: {why}. Records taken \
                     from an earlier answer: {kept}; from what the repository \
                     itself says: {missing}",
                    self.0.service,
                ),
                self.0.service.as_str(),
            )
            .suggest(fix),
        )
    }

    /// The collector that reports the issue, once the requests are done.
    pub(super) fn report(&self) -> Option<Arc<dyn Collector>> {
        Some(Arc::new(Report {
            source: format!("{}#unanswered", self.0.service),
            issue:  self.issue()?,
            of:     self.0.clone(),
        }))
    }
}

struct Report {
    source: String,
    issue:  Diagnostic,
    of:     Arc<Shared>,
}

#[async_trait]
impl Collector for Report {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.of.project,
            processor: self.of.processor.as_str(),
            source:    &self.source,
            describes: Described::Address,
        })
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let observer = Observer {
            project:   &self.of.project,
            processor: self.of.processor.as_str(),
            source:    &self.source,
        };
        observer
            .contribute(output, &self.of.processor, self.issue.clone())
            .await?;
        Ok(
            identity(PERSON_SERVICE_UNAVAILABLE, &[&self.issue.message])
                .into_string(),
        )
    }
}
