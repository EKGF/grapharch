//! One bounded HTTPS image, retained in the graph rather than fetched by
//! renderers.
use {
    anyhow::{Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        ImageAsset,
        SourceIdentity,
        dataset::identity,
        diagnostics::{Diagnostic, Severity},
        image_assets::{
            MAX_IMAGE_BYTES,
            {self},
        },
        namespace::{RDF_TYPE, term},
        remote_image::{CacheMode, RemoteImageCache},
        rfc3339::Rfc3339,
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad},
    std::time::Duration,
};

/// The longest a remote image fetch may take, connection to last byte, so a
/// hanging host cannot stall a build.
pub const REMOTE_IMAGE_FETCH_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest establishing a connection to a remote image host may take.
pub const REMOTE_IMAGE_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Stable diagnostic code of a remote image whose host could not deliver it.
pub const REMOTE_IMAGE_UNAVAILABLE: &str = "remote-image-unavailable";

/// What a fetch brought.
enum Fetched {
    Image {
        bytes: Vec<u8>,
        mime:  String,
    },
    /// Nothing but the recorded cause. That cause is the content of the
    /// contribution, so a host failing differently is another revision.
    Unavailable {
        revision: String,
    },
}

pub struct HttpImage {
    project:   String,
    url:       String,
    processor: String,
    id:        NamedNode,
    cache:     Option<(RemoteImageCache, CacheMode)>,
}
impl HttpImage {
    pub fn new(project: &str, url: &str) -> Result<Self> {
        let parsed = url::Url::parse(url)?;
        ensure!(
            parsed.scheme() == "https" &&
                parsed.username().is_empty() &&
                parsed.password().is_none() &&
                parsed.fragment().is_none(),
            "images require credential-free HTTPS URLs"
        );
        Ok(Self {
            project:   project.into(),
            url:       url.into(),
            processor: identity("http-image-collector", &[project, url])
                .into_string(),
            id:        identity("image-asset", &[project, url]),
            cache:     None,
        })
    }

    /// Keep fetched bytes in `cache`; with [`CacheMode::CacheOnly`] the
    /// image comes only from the cache.
    pub fn with_cache(
        mut self,
        cache: RemoteImageCache,
        mode: CacheMode,
    ) -> Self {
        self.cache = Some((cache, mode));
        self
    }

    pub fn id(&self) -> NamedNode { self.id.clone() }

    fn asset(&self) -> ImageAsset<'_> {
        ImageAsset {
            project:   &self.project,
            processor: &self.processor,
            source:    &self.url,
            id:        &self.id,
        }
    }

    /// The image, or the revision of its recorded fetch failure: an unreachable
    /// or misbehaving image host is a source problem, so the image is linked
    /// instead of embedded, like an uncached image of an offline build.
    async fn fetch(&self, stream: &mut ContributionStream) -> Result<Fetched> {
        let client = Self::client()?;
        match self.fetch_bytes(&client).await {
            Ok((bytes, mime)) => Ok(Fetched::Image { bytes, mime }),
            Err(error) => {
                self.asset()
                    .observer()
                    .contribute(
                        stream,
                        &self.id,
                        Diagnostic::new(
                            Severity::Warning,
                            REMOTE_IMAGE_UNAVAILABLE,
                            format!(
                                "remote image {} could not be fetched \
                                 ({error:#}); it is linked instead of embedded",
                                self.url
                            ),
                            self.url.as_str(),
                        )
                        .suggest(
                            "Check that the image host is reachable and \
                             serves the image, then build again",
                        ),
                    )
                    .await?;
                self.mark_unavailable(stream).await?;
                Ok(Fetched::Unavailable {
                    revision: identity("remote-image-unavailable", &[
                        &format!("{error:#}"),
                    ])
                    .into_string(),
                })
            },
        }
    }

    /// Record that this allowed image has no retained bytes, so publications
    /// link it rather than require its bytes.
    async fn mark_unavailable(
        &self,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        stream
            .write(Quad::new(
                self.id.clone(),
                NamedNode::new_unchecked(RDF_TYPE),
                term("UnavailableRemoteImage"),
                GraphName::DefaultGraph,
            ))
            .await
    }
}
#[async_trait]
impl Collector for HttpImage {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: &self.processor,
            source:    &self.url,
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let cached = match &self.cache {
            Some((cache, CacheMode::CacheOnly)) => {
                match cache.lookup(&self.url).await? {
                    Some(cached) => cached,
                    None => {
                        // Offline: an uncached image is absent, and linked
                        // where delivery allows.
                        self.asset()
                            .observer()
                            .contribute(
                                stream,
                                &self.id,
                                Diagnostic::new(
                                    Severity::Warning,
                                    "remote-image-not-cached",
                                    format!(
                                        "remote image {} is not cached and an \
                                         offline build does not fetch it; it \
                                         is linked instead of embedded",
                                        self.url
                                    ),
                                    self.url.as_str(),
                                )
                                .suggest(
                                    "Build once without --offline to cache \
                                     the image",
                                ),
                            )
                            .await?;
                        self.mark_unavailable(stream).await?;
                        return Ok("remote-image-not-cached-v1".into());
                    },
                }
            },
            Some((cache, CacheMode::Network)) => {
                let (bytes, mime) = match self.fetch(stream).await? {
                    Fetched::Image { bytes, mime } => (bytes, mime),
                    Fetched::Unavailable { revision } => return Ok(revision),
                };
                if image_assets::validate(&bytes, &mime).is_err() {
                    return self
                        .asset()
                        .write_checked(&bytes, &mime, stream)
                        .await;
                }
                cache.store(&self.url, &bytes, &mime).await?
            },
            None => {
                let (bytes, mime) = match self.fetch(stream).await? {
                    Fetched::Image { bytes, mime } => (bytes, mime),
                    Fetched::Unavailable { revision } => return Ok(revision),
                };
                return self.asset().write_checked(&bytes, &mime, stream).await;
            },
        };
        let revision = self
            .asset()
            .write_checked(&cached.bytes, &cached.mime, stream)
            .await?;
        stream
            .write(Quad::new(
                self.id.clone(),
                NamedNode::new_unchecked("http://purl.org/dc/terms/created"),
                Literal::new_typed_literal(
                    cached.fetched.to_rfc3339(),
                    NamedNode::new_unchecked(
                        "http://www.w3.org/2001/XMLSchema#dateTime",
                    ),
                ),
                GraphName::DefaultGraph,
            ))
            .await?;
        Ok(revision)
    }
}

impl HttpImage {
    /// The bounded HTTPS client; failing to build it is not a source
    /// problem.
    fn client() -> Result<reqwest::Client> {
        Ok(reqwest::Client::builder()
            .timeout(REMOTE_IMAGE_FETCH_TIMEOUT)
            .connect_timeout(REMOTE_IMAGE_CONNECT_TIMEOUT)
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 3 {
                    attempt.error("image redirect limit exceeded")
                } else if attempt.url().scheme() != "https" ||
                    !attempt.url().username().is_empty() ||
                    attempt.url().password().is_some()
                {
                    attempt.error("unsafe image redirect")
                } else {
                    attempt.follow()
                }
            }))
            .build()?)
    }

    async fn fetch_bytes(
        &self,
        client: &reqwest::Client,
    ) -> Result<(Vec<u8>, String)> {
        let mut response = client
            .get(&self.url)
            .header(
                reqwest::header::ACCEPT,
                "image/svg+xml,image/png,image/jpeg",
            )
            .send()
            .await?
            .error_for_status()?;
        ensure!(
            response
                .content_length()
                .is_none_or(|n| n <= MAX_IMAGE_BYTES as u64),
            "image exceeds 8 MiB budget"
        );
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .ok_or_else(|| {
                anyhow::anyhow!("image response has no Content-Type")
            })?
            .to_str()?
            .split(';')
            .next()
            .unwrap()
            .trim()
            .to_owned();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() <= MAX_IMAGE_BYTES,
                "image exceeds 8 MiB budget"
            );
            bytes.extend_from_slice(&chunk);
        }
        Ok((bytes, mime))
    }
}
