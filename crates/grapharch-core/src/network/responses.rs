//! Answers of web services kept by URL, for builds that cannot ask again.
//!
//! Layout: `<dir>/<sha256 of URL>.json` holds one answer with its URL, fetch
//! time and digest.
use {
    anyhow::{Context, Result, ensure},
    base64::Engine,
    jiff::Timestamp,
    serde::{Deserialize, Serialize},
    sha2::{Digest, Sha256},
    std::path::PathBuf,
    url::Url,
};

/// The largest record read: an answer of 8 MiB in base64 and its fields.
const MAX_RECORD_BYTES: usize = 12 * 1024 * 1024;

/// A directory of recorded answers.
#[derive(Clone, Debug)]
pub struct ResponseCache(PathBuf);

/// One recorded answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedResponse {
    pub body:         Vec<u8>,
    /// The `Content-Type` of the answer, when it says how to read the body.
    pub content_type: Option<String>,
    /// The URL that answered, after redirects.
    pub base:         Url,
    pub fetched:      Timestamp,
}

#[derive(Deserialize, Serialize)]
struct Record {
    url:          Url,
    base:         Url,
    fetched:      Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content_type: Option<String>,
    sha256:       String,
    body:         String,
}

impl ResponseCache {
    /// The cache of the running user, beside its remote images.
    pub fn user() -> Result<Self> {
        Ok(Self::at(
            crate::remote_image::cache_base(&|name| std::env::var_os(name))?
                .join("responses"),
        ))
    }

    pub fn at(directory: impl Into<PathBuf>) -> Self { Self(directory.into()) }

    pub(super) fn record(&self, url: &Url) -> PathBuf {
        self.0.join(format!(
            "{}.json",
            hex::encode(Sha256::digest(url.as_str().as_bytes()))
        ))
    }

    /// The answer recorded for `url`, verified against its digest.
    pub async fn lookup(&self, url: &Url) -> Result<Option<RecordedResponse>> {
        let path = self.record(url);
        let Some(text) =
            async_fs_io::read_string_bounded_if_exists(&path, MAX_RECORD_BYTES)
                .await?
        else {
            return Ok(None);
        };
        let record: Record = serde_json::from_str(&text)
            .with_context(|| format!("recorded response {}", path.display()))?;
        let body = base64::engine::general_purpose::STANDARD
            .decode(&record.body)
            .with_context(|| format!("recorded response {}", path.display()))?;
        ensure!(
            record.url == *url &&
                hex::encode(Sha256::digest(&body)) == record.sha256,
            "recorded response {} does not match its digest",
            path.display()
        );
        Ok(Some(RecordedResponse {
            body,
            content_type: record.content_type,
            base: record.base,
            fetched: record.fetched,
        }))
    }

    /// Keep `body`, which `base` answered to a request of `url` now, and its
    /// `content_type` when that says how to read it.
    pub async fn store(
        &self,
        url: &Url,
        base: &Url,
        content_type: Option<&str>,
        body: &[u8],
    ) -> Result<()> {
        async_fs_io::ensure_dir(&self.0).await?;
        let record = serde_json::to_vec(&Record {
            url:          url.clone(),
            base:         base.clone(),
            fetched:      Timestamp::now(),
            content_type: content_type.map(str::to_owned),
            sha256:       hex::encode(Sha256::digest(body)),
            body:         base64::engine::general_purpose::STANDARD
                .encode(body),
        })?;
        async_fs_io::atomic_write(self.record(url), record.as_slice()).await?;
        Ok(())
    }
}
