//! The forge API trait, bounded requests, and the access policy.
use {
    super::{ForgeCache, ForgeMetadata, github::GitHub, gitlab::GitLab},
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    futures::StreamExt,
    grapharch_core::{
        network::Network,
        repository::forge::{ForgeKind, ForgeRepository},
    },
    std::time::Duration,
};

/// Largest accepted API response.
pub(super) const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// One forge's REST API.
#[async_trait]
pub(crate) trait ForgeApi: Send + Sync {
    /// Base URL every request resolves below.
    fn base(&self) -> &url::Url;

    /// Fetch repository metadata and the latest release.
    async fn metadata(
        &self,
        client: &Client,
        repository: &ForgeRepository,
    ) -> Result<ForgeMetadata>;
}

/// Whether a build may ask a forge API for metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgeAccess {
    /// Ask the forge, reusing a recorded response for the same commit. An
    /// offline build reads only such a response.
    Allowed,
    /// Use Git and manifests only, not even a recorded response; pinned and
    /// reproducible builds.
    Never,
}

/// An HTTP client with an optional bearer token for one API.
pub(crate) struct Client {
    http:    reqwest::Client,
    /// Does not follow redirects.
    visitor: reqwest::Client,
    token:   Option<String>,
    network: Network,
}

impl Client {
    pub(crate) fn new(
        network: &Network,
        token: Option<String>,
    ) -> Result<Self> {
        let http = |redirect| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(15))
                .redirect(redirect)
                .user_agent(concat!("GraphArch/", env!("CARGO_PKG_VERSION")))
                .build()
        };
        Ok(Self {
            http:    http(reqwest::redirect::Policy::limited(3))?,
            visitor: http(reqwest::redirect::Policy::none())?,
            token:   token.filter(|token| !token.trim().is_empty()),
            network: network.clone(),
        })
    }

    /// Where `url` redirects to, without going there or sending the token;
    /// `Ok(None)` when it does not redirect.
    pub(crate) async fn redirect(
        &self,
        url: url::Url,
    ) -> Result<Option<url::Url>> {
        let response = self
            .network
            .send(self.visitor.head(url.clone()))
            .await
            .with_context(|| format!("HEAD {url}"))?;
        if !response.status().is_redirection() {
            return Ok(None);
        }
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .with_context(|| format!("{url} redirects without a location"))?
            .to_str()?;
        Ok(Some(url.join(location)?))
    }

    /// GET `url`; `Ok(None)` for 404, an error for any other failure.
    pub(crate) async fn get(
        &self,
        url: url::Url,
        headers: &[(&str, &str)],
    ) -> Result<Option<Vec<u8>>> {
        self.get_up_to(url, headers, MAX_RESPONSE_BYTES).await
    }

    /// [`Self::get`] with a response of at most `limit` bytes.
    pub(super) async fn get_up_to(
        &self,
        url: url::Url,
        headers: &[(&str, &str)],
        limit: usize,
    ) -> Result<Option<Vec<u8>>> {
        let mut request = self.http.get(url.clone());
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let response = self
            .network
            .send(request)
            .await
            .with_context(|| format!("GET {url}"))?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        Self::body(response, &url, limit).await.map(Some)
    }

    /// Whether requests carry a token, which GitHub's GraphQL API requires.
    pub(crate) fn has_token(&self) -> bool { self.token.is_some() }

    /// POST the JSON document `body` to `url`, for an answer of at most
    /// `limit` bytes.
    pub(crate) async fn post_json(
        &self,
        url: url::Url,
        body: Vec<u8>,
        limit: usize,
    ) -> Result<Vec<u8>> {
        let mut request = self
            .http
            .post(url.clone())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body);
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let response = self
            .network
            .send(request)
            .await
            .with_context(|| format!("POST {url}"))?;
        Self::body(response, &url, limit).await
    }

    /// The body of a successful `response` from `url`.
    async fn body(
        response: reqwest::Response,
        url: &url::Url,
        limit: usize,
    ) -> Result<Vec<u8>> {
        let response = response
            .error_for_status()
            .with_context(|| format!("request {url}"))?;
        ensure!(
            response.status().is_success(),
            "request {url}: unexpected status {}",
            response.status()
        );
        let mut body = Vec::new(); // bounded: `limit`.
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            ensure!(
                body.len() + chunk.len() <= limit,
                "forge response {url} exceeds {limit} bytes"
            );
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

/// Resolve `path` below `base`, refusing to escape it.
pub(crate) fn below(base: &url::Url, path: &str) -> Result<url::Url> {
    let url = base.join(path)?;
    ensure!(
        url.as_str().starts_with(base.as_str()),
        "forge API path escapes its base"
    );
    Ok(url)
}

/// An API base URL: HTTPS, or HTTP on a loopback host for local mirrors.
pub(super) fn api_base(value: &str) -> Result<url::Url> {
    let mut base = url::Url::parse(value)
        .with_context(|| format!("forge API base {value}"))?;
    if !base.path().ends_with('/') {
        base.set_path(&format!("{}/", base.path()));
    }
    let loopback = matches!(
        base.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]")
    );
    ensure!(
        (base.scheme() == "https" || (base.scheme() == "http" && loopback)) &&
            base.username().is_empty() &&
            base.password().is_none(),
        "forge API base must be HTTPS without credentials: {value}"
    );
    Ok(base)
}

/// The API and token the environment selects for `repository`'s forge:
/// `GITHUB_API_URL`/`GITHUB_TOKEN`, `CI_API_V4_URL`/`GITLAB_TOKEN`.
pub(crate) fn resolve(
    network: &Network,
    repository: &ForgeRepository,
    environment: &dyn Fn(&str) -> Option<String>,
) -> Result<(Box<dyn ForgeApi>, Client)> {
    match repository.kind() {
        ForgeKind::GitHub => {
            let base = environment("GITHUB_API_URL")
                .unwrap_or_else(|| "https://api.github.com/".into());
            Ok((
                Box::new(GitHub::new(api_base(&base)?)),
                Client::new(network, environment("GITHUB_TOKEN"))?,
            ))
        },
        ForgeKind::GitLab => {
            let base = environment("CI_API_V4_URL").unwrap_or_else(|| {
                format!("https://{}/api/v4/", repository.host())
            });
            Ok((
                Box::new(GitLab::new(api_base(&base)?)),
                Client::new(network, environment("GITLAB_TOKEN"))?,
            ))
        },
    }
}

/// Metadata for `repository` at `commit`: cached, else fetched and cached.
pub(crate) async fn fetch(
    network: &Network,
    repository: &ForgeRepository,
    commit: &str,
    cache: &ForgeCache,
    environment: &dyn Fn(&str) -> Option<String>,
) -> Result<ForgeMetadata> {
    let (api, client) = resolve(network, repository, environment)?;
    let key = cache.key(api.base(), repository, commit);
    if let Some(metadata) = cache.load(&key).await? {
        return Ok(metadata);
    }
    let metadata = api.metadata(&client, repository).await?;
    cache.store(&key, &metadata).await?;
    Ok(metadata)
}
