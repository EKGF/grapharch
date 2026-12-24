//! The bounded text of one source file that may declare HTTP APIs.
use {
    super::{axum, fastapi, model::Api, openapi},
    anyhow::{Context, Result, ensure},
    sha2::{Digest, Sha256},
    std::path::Path,
    tokio::io::AsyncReadExt,
};

/// What declares the APIs of a file.
#[derive(Clone, Copy)]
enum ApiLanguage {
    Axum,
    FastApi,
    OpenApi,
}

impl ApiLanguage {
    fn of(path: &Path) -> Self {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("rs") => Self::Axum,
            Some("py") => Self::FastApi,
            _ => Self::OpenApi,
        }
    }

    /// The name a source file must contain to declare an API. Most files of
    /// a repository do not, and none of their problems concern an API.
    fn framework(self) -> Option<&'static [u8]> {
        match self {
            Self::Axum => Some(b"axum"),
            Self::FastApi => Some(b"fastapi"),
            Self::OpenApi => None,
        }
    }
}

pub(super) struct ApiSource {
    language: ApiLanguage,
    text:     String, // bounded: MAX_BYTES.
}

impl ApiSource {
    const MAX_BYTES: usize = 1024 * 1024;

    /// The revision of the file and, when it can declare an API, its text.
    pub(super) async fn read(
        path: &Path,
        relative: &str,
    ) -> Result<(String, Option<Self>)> {
        let language = ApiLanguage::of(path);
        let mut file = async_fs_io::AsyncFile::open(path).await?;
        let mut hash = Sha256::new();
        let mut head = Vec::new(); // bounded: MAX_BYTES and one read.
        let mut tail = Vec::new(); // bounded: one read and a framework name.
        let mut buffer = vec![0u8; 64 * 1024]; // bounded: one read.
        let mut size = 0usize;
        let mut declares = language.framework().is_none();
        loop {
            let read = file.read(&mut buffer).await?;
            if read == 0 {
                break
            }
            let bytes = &buffer[..read];
            hash.update(bytes);
            size += read;
            if head.len() <= Self::MAX_BYTES {
                head.extend_from_slice(bytes);
            }
            if !declares && let Some(name) = language.framework() {
                tail.extend_from_slice(bytes);
                declares = tail.windows(name.len()).any(|part| part == name);
                // A name may lie across two reads.
                tail.drain(..tail.len().saturating_sub(name.len() - 1));
            }
        }
        let revision = format!("api-v2:{}", hex::encode(hash.finalize()));
        if !declares {
            return Ok((revision, None))
        }
        ensure!(
            size <= Self::MAX_BYTES,
            "API source {relative} has {size} bytes, more than the 1 MiB of \
             one API source"
        );
        let text = String::from_utf8(head)
            .with_context(|| format!("API source {relative} is not UTF-8"))?;
        Ok((revision, Some(Self { language, text })))
    }

    pub(super) fn apis(&self) -> Result<Vec<Api>> {
        match self.language {
            ApiLanguage::Axum => axum::parse(&self.text),
            ApiLanguage::FastApi => fastapi::parse(&self.text),
            ApiLanguage::OpenApi => openapi::parse(&self.text),
        }
    }
}
