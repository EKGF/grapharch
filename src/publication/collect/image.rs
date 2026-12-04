//! One bounded HTTPS image, retained in the graph rather than fetched by
//! renderers.
use {
    super::{Collector, SourceIdentity},
    crate::publication::{
        RDF_TYPE,
        dataset::identity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        image_assets::{self, MAX_IMAGE_BYTES},
        remote_image::{CacheMode, RemoteImageCache},
        term,
        writer::ContributionStream,
    },
    anyhow::{Result, ensure},
    async_trait::async_trait,
    base64::{Engine, engine::general_purpose::STANDARD},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::time::Duration,
};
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

    async fn fetch(&self) -> Result<(Vec<u8>, String)> {
        self.fetch_bytes().await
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
                        return Ok("remote-image-not-cached-v1".into());
                    },
                }
            },
            Some((cache, CacheMode::Network)) => {
                let (bytes, mime) = self.fetch().await?;
                if image_assets::validate(&bytes, &mime).is_err() {
                    return self
                        .asset()
                        .write_checked(&bytes, &mime, stream)
                        .await;
                }
                cache.store(&self.url, &bytes, &mime).await?
            },
            None => {
                let (bytes, mime) = self.fetch().await?;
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
    async fn fetch_bytes(&self) -> Result<(Vec<u8>, String)> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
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
            .build()?;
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

pub(crate) struct ImageAsset<'a> {
    pub project:   &'a str,
    pub processor: &'a str,
    pub source:    &'a str,
    pub id:        &'a NamedNode,
}
/// Stable diagnostic code of an image that failed validation and was skipped.
pub(crate) const INVALID_IMAGE: &str = "invalid-image-skipped";

impl ImageAsset<'_> {
    /// Who reports this image's quality issues.
    pub(crate) fn observer(&self) -> Observer<'_> {
        Observer {
            project:   self.project,
            processor: self.processor,
            source:    self.source,
        }
    }

    /// Retain the image, or, when it fails validation, skip it with an
    /// `invalid-image-skipped` issue: its references then show their
    /// alternative text.
    pub async fn write_checked(
        &self,
        bytes: &[u8],
        mime: &str,
        stream: &mut ContributionStream,
    ) -> Result<String> {
        if let Err(error) = image_assets::validate_with(
            bytes,
            mime,
            image_assets::SvgRemoteImages::Https,
        ) {
            self.observer()
                .contribute(
                    stream,
                    self.id,
                    Diagnostic::new(
                        Severity::Error,
                        INVALID_IMAGE,
                        format!(
                            "{error:#}; the image is not published and its \
                             references show their alternative text"
                        ),
                        self.id.as_str(),
                    )
                    .at(SourceLocation::file(self.source))
                    .suggest(
                        "Re-export the image as a self-contained SVG, PNG or \
                         JPEG without scripts or external resources",
                    ),
                )
                .await?;
            return Ok(format!("skipped-image-v1:{}", self.source));
        }
        self.write(bytes, mime, stream).await
    }

    fn quad(
        &self,
        subject: &NamedNode,
        field: &str,
        value: impl Into<Term>,
    ) -> Quad {
        Quad::new(
            subject.clone(),
            if field == "type" {
                NamedNode::new_unchecked(RDF_TYPE)
            } else {
                term(field)
            },
            value,
            GraphName::DefaultGraph,
        )
    }

    pub async fn write(
        &self,
        bytes: &[u8],
        mime: &str,
        stream: &mut ContributionStream,
    ) -> Result<String> {
        // The allowlist applies where the image is published.
        image_assets::validate_with(
            bytes,
            mime,
            image_assets::SvgRemoteImages::Https,
        )?;
        let digest = hex::encode(Sha256::digest(bytes));
        let extension = match mime {
            "image/svg+xml" => "svg",
            "image/png" => "png",
            "image/jpeg" => "jpg",
            _ => unreachable!(),
        };
        let route = format!(
            "assets/image-{}.{}",
            hex::encode(Sha256::digest(self.source.as_bytes())),
            extension
        );
        let contribution = identity("contribution", &[
            self.project,
            self.processor,
            self.source,
        ]);
        for quad in [
            self.quad(self.id, "type", term("BinaryAsset")),
            self.quad(
                self.id,
                "route",
                Literal::new_simple_literal(route),
            ),
            self.quad(
                self.id,
                "format",
                Literal::new_simple_literal(mime),
            ),
            self.quad(
                self.id,
                "sourcePath",
                Literal::new_simple_literal(self.source),
            ),
            self.quad(
                self.id,
                "contentDigest",
                Literal::new_simple_literal(&digest),
            ),
            self.quad(
                self.id,
                "contentSize",
                Literal::from(bytes.len() as i64),
            ),
            self.quad(self.id, "contribution", contribution),
        ] {
            stream.write(quad).await?;
        }
        for (index, bytes) in
            bytes.chunks(image_assets::IMAGE_CHUNK_BYTES).enumerate()
        {
            let chunk = identity("image-chunk", &[
                self.id.as_str(),
                &index.to_string(),
            ]);
            for quad in [
                self.quad(self.id, "chunk", chunk.clone()),
                self.quad(&chunk, "order", Literal::from(index as u32)),
                self.quad(
                    &chunk,
                    "base64",
                    Literal::new_simple_literal(STANDARD.encode(bytes)),
                ),
            ] {
                stream.write(quad).await?;
            }
        }
        Ok(format!("retained-image-v1:{digest}"))
    }
}
