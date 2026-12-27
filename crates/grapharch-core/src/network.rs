//! The one way a build reaches the network.
//!
//! Every request of a collector goes through the [`Network`] of its build,
//! which the dataset carries and [`ContributionStream::network`] returns. An
//! offline build refuses each of them there, so a collector cannot forget to
//! ask. The same place remembers which hosts answered that their rate limit
//! is used up, and refuses further requests to them in the same build.
//!
//! [`ContributionStream::network`]: crate::writer::ContributionStream::network
mod responses;

pub use responses::{RecordedResponse, ResponseCache};
use {
    crate::rfc3339::Rfc3339,
    anyhow::Result,
    jiff::{SignedDuration, Timestamp},
    reqwest::{RequestBuilder, Response, StatusCode, header::HeaderMap},
    std::{
        collections::BTreeMap,
        fmt,
        sync::{Arc, Mutex, PoisonError},
    },
    url::Url,
};

/// Whether and how one build may use the network. Clones share what the
/// build has learned about the hosts.
#[derive(Clone, Debug)]
pub struct Network {
    state:  Arc<State>,
    logins: bool,
}

#[derive(Debug, Default)]
struct State {
    offline:   bool,
    preview:   bool,
    /// Where answers are recorded; the running user's cache when unset.
    responses: Option<ResponseCache>,
    // bounded: one per host that a build asks.
    exhausted: Mutex<BTreeMap<String, RateLimit>>,
}

/// A host's answer that no more requests are allowed for now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateLimit {
    /// When requests are allowed again, when the host says so.
    pub resets: Option<Timestamp>,
}

/// Why a request brought no response.
#[derive(Debug)]
pub enum NetworkError {
    /// The build is offline: nothing was sent.
    Offline(Url),
    /// The host's rate limit is used up, now or by an earlier request of the
    /// same build.
    RateLimited { host: String, limit: RateLimit },
    /// The host was unreachable or broke off the transfer.
    Transport(reqwest::Error),
}

impl NetworkError {
    /// Whether `error` is, or was caused by, the refusal of an offline build.
    pub fn is_offline(error: &anyhow::Error) -> bool {
        matches!(Self::of(error), Some(Self::Offline(_)))
    }

    /// The network error that `error` is or was caused by.
    pub fn of(error: &anyhow::Error) -> Option<&Self> {
        error.chain().find_map(|cause| cause.downcast_ref())
    }
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offline(url) => {
                write!(f, "an offline build does not request {url}")
            },
            Self::RateLimited { host, limit } => {
                write!(f, "the rate limit of {host} is used up")?;
                match limit.resets {
                    Some(time) => {
                        write!(f, "; the limit resets at {}", time.to_rfc3339())
                    },
                    None => f.write_str(", and it did not say until when"),
                }
            },
            Self::Transport(_) => f.write_str("the request failed"),
        }
    }
}

impl std::error::Error for NetworkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transport(error) => Some(error),
            Self::Offline(_) | Self::RateLimited { .. } => None,
        }
    }
}

impl From<reqwest::Error> for NetworkError {
    fn from(error: reqwest::Error) -> Self { Self::Transport(error) }
}

impl Network {
    /// A build that may use the network.
    pub fn online() -> Self { Self { state: Arc::default(), logins: false } }

    /// A build that sends nothing and reads only what earlier builds kept.
    pub fn offline() -> Self {
        Self {
            state:  Arc::new(State { offline: true, ..State::default() }),
            logins: false,
        }
    }

    /// This access with its recorded answers in `responses`.
    pub fn recording(self, responses: ResponseCache) -> Self {
        Self {
            state:  Arc::new(State {
                offline:   self.state.offline,
                preview:   self.state.preview,
                responses: Some(responses),
                exhausted: Mutex::default(),
            }),
            logins: self.logins,
        }
    }

    /// This access for a build that only its author sees. It goes on without
    /// a source elsewhere that cannot be read, see
    /// [`MissingSource`](crate::MissingSource).
    pub fn previewing(self) -> Self {
        Self {
            state:  Arc::new(State {
                offline:   self.state.offline,
                preview:   true,
                responses: self.state.responses.clone(),
                exhausted: Mutex::default(),
            }),
            logins: self.logins,
        }
    }

    pub fn is_preview(&self) -> bool { self.state.preview }

    /// This access for a build of the project's own sources: an endpoint
    /// they name may receive the login that the person who builds has for it.
    pub fn with_logins(self) -> Self { Self { logins: true, ..self } }

    /// This access for the sources of another project, such as a showcase.
    /// Its definitions could otherwise publish what only a login shows.
    pub fn without_logins(&self) -> Self {
        Self { logins: false, ..self.clone() }
    }

    /// Whether a source may receive a login.
    pub fn uses_logins(&self) -> bool { self.logins && !self.state.offline }

    pub fn is_offline(&self) -> bool { self.state.offline }

    /// The recorded answers of earlier builds.
    pub fn responses(&self) -> Result<ResponseCache> {
        self.state
            .responses
            .clone()
            .map_or_else(ResponseCache::user, Ok)
    }

    /// Refuse `url` when the build is offline or its host answered that the
    /// rate limit is used up. For a transport that does not use
    /// [`Self::send`].
    pub fn permit(&self, url: &Url) -> Result<(), NetworkError> {
        if self.state.offline {
            return Err(NetworkError::Offline(url.clone()));
        }
        let host = Self::host(url);
        let exhausted = self
            .state
            .exhausted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&host)
            .copied();
        match exhausted {
            Some(limit) => Err(NetworkError::RateLimited { host, limit }),
            None => Ok(()),
        }
    }

    /// Send `request` when it is permitted. A response with any other status
    /// than an exhausted rate limit is the caller's to judge.
    pub async fn send(
        &self,
        request: RequestBuilder,
    ) -> Result<Response, NetworkError> {
        let (client, request) = request.build_split();
        let request = request?;
        self.permit(request.url())?;
        let host = Self::host(request.url());
        let response = client.execute(request).await?;
        if let Some(limit) =
            RateLimit::of(response.status(), response.headers())
        {
            self.state
                .exhausted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(host.clone(), limit);
            return Err(NetworkError::RateLimited { host, limit });
        }
        Ok(response)
    }

    fn host(url: &Url) -> String {
        let host = url.host_str().unwrap_or_default();
        match url.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_owned(),
        }
    }
}

impl RateLimit {
    /// The limit that a response reports: `429`, or GitHub's `403` with no
    /// requests remaining or a time to retry after.
    fn of(status: StatusCode, headers: &HeaderMap) -> Option<Self> {
        let number = |name: &str| {
            headers.get(name)?.to_str().ok()?.trim().parse::<i64>().ok()
        };
        let retry = number("retry-after");
        let exhausted = status == StatusCode::TOO_MANY_REQUESTS ||
            (status == StatusCode::FORBIDDEN &&
                (retry.is_some() ||
                    number("x-ratelimit-remaining") == Some(0)));
        exhausted.then(|| {
            Self {
                resets: retry
                    .and_then(|seconds| {
                        Timestamp::now()
                            .checked_add(SignedDuration::from_secs(seconds))
                            .ok()
                    })
                    .or_else(|| {
                        Timestamp::from_second(number("x-ratelimit-reset")?)
                            .ok()
                    }),
            }
        })
    }
}

#[cfg(test)]
mod tests;
