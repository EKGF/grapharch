//! One explicit HTTP RDF document, retained as native assertions with
//! provenance.
use {
    crate::unavailable::{
        REMOTE_RDF_CONNECT_TIMEOUT,
        REMOTE_RDF_FETCH_TIMEOUT,
        Unavailable,
    },
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    futures::StreamExt,
    grapharch_collector_support::{
        blank_nodes::BlankNodes,
        content_terms::ContentTerms,
        module_hints::ModuleHints,
    },
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        diagnostic_graph::Observer,
        network::{Network, NetworkError},
        writer::ContributionStream,
    },
    grapharch_rdf_io::rdf::{ContentType, RdfSyntax, ReadBounds},
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::io::SeekFrom,
    tokio::io::{AsyncWriteExt, BufReader, BufWriter},
};

const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// Collect one explicitly typed RDF document from an HTTP(S) URL.
pub struct RdfUrl {
    project:   NamedNode,
    processor: NamedNode,
    url:       url::Url,
    format:    RdfSyntax,
    /// A verified local copy of the document, read instead of fetching it.
    copy:      Option<std::path::PathBuf>,
}

/// One RDF document that [`get`] delivers.
pub struct FetchedRdf {
    /// The base IRI of the document: its URL after redirects.
    pub base:         url::Url,
    /// The `Content-Type` of the response, when it names an RDF syntax. A
    /// neutral one says nothing of the document: a server that does not know
    /// it is XML guesses the charset too.
    pub content_type: Option<String>,
    pub body:         futures::stream::BoxStream<'static, Result<Vec<u8>>>,
}

/// A document in an anonymous file, ready to be parsed.
struct SpooledRdf {
    base:         url::Url,
    content_type: ContentType,
    file:         async_fs_io::AsyncFile,
    revision:     String,
}

pub fn checked_url(value: &str) -> Result<url::Url> {
    let url = url::Url::parse(value)?;
    ensure!(
        matches!(url.scheme(), "http" | "https") &&
            url.host_str().is_some() &&
            url.username().is_empty() &&
            url.password().is_none() &&
            url.fragment().is_none(),
        "RDF URL requires credential-free HTTP(S) without a fragment"
    );
    Ok(url)
}

/// GET one RDF document of `format` from a checked HTTP(S) URL: the
/// response body as a byte stream, with what else the response says about it.
/// Callers bound the bytes they read from the stream. A host that
/// does not deliver the document fails with [`Unavailable`]. An offline build
/// reads the answer that [`keep`] recorded.
pub async fn get(
    network: &Network,
    url: &url::Url,
    format: RdfSyntax,
) -> Result<FetchedRdf> {
    if network.is_offline() {
        let Some(kept) = network.responses()?.lookup(url).await? else {
            return Err(Unavailable(NetworkError::Offline(url.clone())).into());
        };
        let body = kept.body;
        return Ok(FetchedRdf {
            base:         kept.base,
            content_type: kept.content_type,
            body:         futures::stream::once(async move { Ok(body) })
                .boxed(),
        });
    }
    let client = reqwest::Client::builder()
        .timeout(REMOTE_RDF_FETCH_TIMEOUT)
        .connect_timeout(REMOTE_RDF_CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 3 {
                attempt.error("RDF URL redirect limit exceeded")
            } else if checked_url(attempt.url().as_str()).is_err() {
                attempt.error("unsafe RDF URL redirect")
            } else {
                attempt.follow()
            }
        }))
        .build()?;
    let response = network
        .send(
            client
                .get(url.clone())
                .header(reqwest::header::ACCEPT, format.media_type()),
        )
        .await
        .and_then(|response| Ok(response.error_for_status()?))
        .map_err(Unavailable)?;
    ensure!(
        response
            .content_length()
            .is_none_or(|size| size <= MAX_BYTES),
        "RDF URL exceeds 8 MiB byte limit"
    );
    let mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .ok_or_else(|| {
            anyhow::anyhow!("RDF URL response requires Content-Type")
        })?
        .to_str()?;
    ensure!(
        RdfSyntax::from_media_type(mime) == Some(format) ||
            matches!(
                mime.split(';').next().unwrap_or(mime).trim(),
                "text/plain" | "application/octet-stream"
            ),
        "RDF URL Content-Type disagrees with configured format"
    );
    let content_type =
        RdfSyntax::from_media_type(mime).map(|_| mime.to_owned());
    ensure!(
        response
            .headers()
            .get(reqwest::header::CONTENT_ENCODING)
            .is_none_or(|value| value == "identity"),
        "RDF URL uses unsupported content encoding"
    );
    let base = checked_url(response.url().as_str())?;
    let body = response
        .bytes_stream()
        .map(|chunk| {
            chunk
                .map(|chunk| chunk.to_vec())
                .map_err(|error| Unavailable(error.into()).into())
        })
        .boxed();
    Ok(FetchedRdf { base, content_type, body })
}

/// Keep the complete document `url` delivered as it is, and the
/// `content_type` that the response gave it, for offline builds. A cache
/// that cannot be written does not fail the build that has the document.
pub async fn keep(
    network: &Network,
    url: &url::Url,
    base: &url::Url,
    content_type: Option<&str>,
    body: &[u8],
) {
    if network.is_offline() {
        return;
    }
    let kept = async {
        network
            .responses()?
            .store(url, base, content_type, body)
            .await
    };
    if let Err(error) = kept.await {
        tracing::warn!("{url} was not kept for offline builds: {error:#}");
    }
}

impl RdfUrl {
    /// Bind the parser format; an RDF-specific transport type must agree.
    pub fn new(
        project: &str,
        processor: &str,
        source: &str,
        mime: &str,
    ) -> Result<Self> {
        let format = RdfSyntax::from_media_type(mime).ok_or_else(|| {
            anyhow::anyhow!("unsupported RDF URL media type {mime}")
        })?;
        Ok(Self {
            project: NamedNode::new(project)?,
            processor: NamedNode::new(processor)?,
            url: checked_url(source)?,
            format,
            copy: None,
        })
    }

    /// Read the document from `copy`, a verified copy of the URL's content,
    /// instead of fetching it. The document keeps its URL as identity and
    /// base IRI.
    pub fn with_copy(mut self, copy: std::path::PathBuf) -> Self {
        self.copy = Some(copy);
        self
    }

    async fn fetch(&self, network: &Network) -> Result<FetchedRdf> {
        get(network, &self.url, self.format).await
    }

    /// The copy's bytes as a stream; its base IRI is the document URL.
    async fn read_copy(&self, copy: &std::path::Path) -> Result<FetchedRdf> {
        let bytes = async_fs_io::read_bounded(copy, MAX_BYTES as usize).await?;
        let body = futures::stream::once(async move { Ok(bytes) }).boxed();
        Ok(FetchedRdf { base: self.url.clone(), content_type: None, body })
    }
}

#[async_trait]
impl Collector for RdfUrl {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: self.processor.as_str(),
            source:    self.url.as_str(),
            describes: Described::Address,
        })
    }

    fn states_rdf(&self) -> bool { true }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let SpooledRdf { base, content_type, file, revision } =
            match self.download(output.network()).await {
                Ok(downloaded) => downloaded,
                Err(error) if Unavailable::is(&error) => {
                    let observer = Observer {
                        project:   self.project.as_str(),
                        processor: self.processor.as_str(),
                        source:    self.url.as_str(),
                    };
                    Unavailable::report(&observer, &self.url, &error, output)
                        .await?;
                    // The recorded cause is the content of this contribution,
                    // so a host failing differently is another revision.
                    return Ok(identity("rdf-url-unavailable", &[&format!(
                        "{error:#}"
                    )])
                    .into_string());
                },
                Err(error) => return Err(error),
            };
        let mut blanks = BlankNodes::new(
            self.project.as_str(),
            self.processor.as_str(),
            self.url.as_str(),
            &revision,
        );
        let mut modules = ModuleHints::default();
        let mut terms = ContentTerms::new(
            Observer {
                project:   self.project.as_str(),
                processor: self.processor.as_str(),
                source:    self.url.as_str(),
            },
            self.role(),
        );
        let mut parser = content_type.reader(
            BufReader::new(file),
            base.as_str(),
            ReadBounds::for_document(
                std::num::NonZeroUsize::new(MAX_BYTES as usize)
                    .expect("the RDF URL byte limit is positive"),
            ),
        )?;
        while let Some(quad) = parser.next_quad().await? {
            if !terms.accepts(output, &quad).await? {
                continue;
            }
            let quad = blanks.normalize(quad);
            modules.observe(&quad)?;
            output.write(quad).await?;
        }
        terms.finish(output).await?;
        for quad in modules.finish()? {
            output.write(quad).await?;
        }
        Ok(revision)
    }
}

impl RdfUrl {
    /// Spool the bounded document before any statement is written, so a
    /// transfer that breaks off leaves no partial contribution.
    async fn download(&self, network: &Network) -> Result<SpooledRdf> {
        let FetchedRdf { base, content_type: stated, mut body } =
            match &self.copy {
                Some(copy) => self.read_copy(copy).await?,
                None => self.fetch(network).await?,
            };
        let content_type = ContentType::parse(
            stated.as_deref().unwrap_or(self.format.media_type()),
        )?
        .context("the RDF URL has no RDF format")?;
        let spool =
            async_fs_io::AsyncFile::anonymous(std::env::temp_dir()).await?;
        let mut spool = BufWriter::new(spool);
        let mut hash = Sha256::new();
        hash.update(format!("{}\n{base}\n{content_type}\n", self.url));
        let mut size = 0u64;
        let mut fetched = Vec::new(); // bounded: MAX_BYTES.
        while let Some(chunk) = body.next().await {
            let chunk = chunk?;
            size += chunk.len() as u64;
            ensure!(
                size <= MAX_BYTES,
                "RDF URL exceeds 8 MiB byte limit"
            );
            hash.update(&chunk);
            spool.write_all(&chunk).await?;
            if self.copy.is_none() {
                fetched.extend_from_slice(&chunk);
            }
        }
        spool.flush().await?;
        if self.copy.is_none() {
            keep(
                network,
                &self.url,
                &base,
                stated.as_deref(),
                &fetched,
            )
            .await;
        }
        let mut file = spool.into_inner();
        file.seek(SeekFrom::Start(0)).await?;
        let revision = format!("rdf-url-v1:{}", hex::encode(hash.finalize()));
        Ok(SpooledRdf { base, content_type, file, revision })
    }
}
