//! Fetched remote images kept by content hash, with their provenance: the
//! source URL, fetch date, digest and content type. An offline build reads
//! only this cache, so its PDF is complete without the network.
//!
//! Layout: `<dir>/blobs/<sha256>` holds the bytes and
//! `<dir>/sources/<sha256 of URL>.nt` the provenance as N-Triples.
use {
    anyhow::{Context, Result, bail, ensure},
    chrono::{DateTime, Utc},
    oxrdf::{Literal, NamedNode, NamedOrBlankNode, Term, Triple},
    oxrdfio::{RdfFormat, RdfParser, RdfSerializer},
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
};

const DCT: &str = "http://purl.org/dc/terms/";
const PROV_DERIVED: &str = "http://www.w3.org/ns/prov#wasDerivedFrom";
const DIGEST: &str = "https://ekgf.org/ontology/grapharch#contentDigest";

/// Whether collection may contact image hosts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheMode {
    /// Fetch, and refresh the cache.
    #[default]
    Network,
    /// Use only the cache, as `--offline` and pinned builds do.
    CacheOnly,
}

/// One cached image.
#[derive(Clone, Debug)]
pub(crate) struct CachedImage {
    pub(crate) bytes:   Vec<u8>,
    pub(crate) mime:    String,
    pub(crate) fetched: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct RemoteImageCache {
    dir: PathBuf,
}

impl RemoteImageCache {
    /// `GRAPHARCH_CACHE_DIR`, else `$XDG_CACHE_HOME/grapharch`, else
    /// `~/.cache/grapharch`, each followed by `remote-images`.
    pub fn user() -> Result<Self> {
        let base = if let Some(dir) = std::env::var_os("GRAPHARCH_CACHE_DIR") {
            PathBuf::from(dir)
        } else if let Some(dir) = std::env::var_os("XDG_CACHE_HOME") {
            PathBuf::from(dir).join("grapharch")
        } else {
            PathBuf::from(
                std::env::var_os("HOME")
                    .context("HOME is not set; set GRAPHARCH_CACHE_DIR")?,
            )
            .join(".cache/grapharch")
        };
        Ok(Self::at(base.join("remote-images")))
    }

    pub fn at(dir: impl Into<PathBuf>) -> Self { Self { dir: dir.into() } }

    fn record(&self, url: &str) -> PathBuf {
        self.dir.join("sources").join(format!(
            "{}.nt",
            hex::encode(Sha256::digest(url.as_bytes()))
        ))
    }

    fn blob(&self, digest: &str) -> PathBuf {
        self.dir.join("blobs").join(digest)
    }

    /// The cached image of `url`, verified against its recorded digest.
    pub(crate) async fn lookup(
        &self,
        url: &str,
    ) -> Result<Option<CachedImage>> {
        let record = self.record(url);
        let text = match tokio::fs::read_to_string(&record).await {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(None);
            },
            Err(error) => return Err(error.into()),
        };
        let (mut mime, mut digest, mut fetched) = (None, None, None);
        for triple in RdfParser::from_format(RdfFormat::NTriples)
            .for_slice(text.as_bytes())
        {
            let triple = triple?;
            let Term::Literal(value) = &triple.object else {
                continue;
            };
            match triple.predicate.as_str() {
                p if p == format!("{DCT}format") => {
                    mime = Some(value.value().to_owned())
                },
                p if p == DIGEST => digest = Some(value.value().to_owned()),
                p if p == format!("{DCT}created") => {
                    fetched = Some(
                        DateTime::parse_from_rfc3339(value.value())?
                            .with_timezone(&Utc),
                    );
                },
                _ => {},
            }
        }
        let (Some(mime), Some(digest), Some(fetched)) = (mime, digest, fetched)
        else {
            bail!(
                "incomplete remote image cache record {}",
                record.display()
            )
        };
        let bytes = tokio::fs::read(self.blob(&digest)).await?;
        ensure!(
            hex::encode(Sha256::digest(&bytes)) == digest,
            "cached remote image {url} does not match its digest"
        );
        Ok(Some(CachedImage { bytes, mime, fetched }))
    }

    /// Keep `bytes` fetched from `url` now.
    pub(crate) async fn store(
        &self,
        url: &str,
        bytes: &[u8],
        mime: &str,
    ) -> Result<CachedImage> {
        let digest = hex::encode(Sha256::digest(bytes));
        let fetched = Utc::now();
        tokio::fs::create_dir_all(self.dir.join("blobs")).await?;
        tokio::fs::create_dir_all(self.dir.join("sources")).await?;
        write_atomic(&self.blob(&digest), bytes).await?;
        let subject = NamedNode::new(format!("urn:sha256:{digest}"))?;
        let mut serializer = RdfSerializer::from_format(RdfFormat::NTriples)
            .for_writer(Vec::new());
        for (predicate, object) in [
            (
                PROV_DERIVED.to_owned(),
                Term::from(NamedNode::new(url)?),
            ),
            (
                format!("{DCT}created"),
                Literal::new_typed_literal(
                    fetched.to_rfc3339(),
                    NamedNode::new_unchecked(
                        "http://www.w3.org/2001/XMLSchema#dateTime",
                    ),
                )
                .into(),
            ),
            (
                format!("{DCT}format"),
                Literal::new_simple_literal(mime).into(),
            ),
            (
                DIGEST.to_owned(),
                Literal::new_simple_literal(&digest).into(),
            ),
        ] {
            serializer.serialize_triple(&Triple::new(
                NamedOrBlankNode::NamedNode(subject.clone()),
                NamedNode::new(predicate)?,
                object,
            ))?;
        }
        write_atomic(&self.record(url), &serializer.finish()?).await?;
        Ok(CachedImage {
            bytes: bytes.to_vec(),
            mime: mime.to_owned(),
            fetched,
        })
    }
}

async fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    tokio::fs::write(&temporary, bytes).await?;
    tokio::fs::rename(&temporary, path).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::RemoteImageCache;

    #[tokio::test]
    async fn stored_images_return_with_their_provenance() {
        let dir = tempfile::tempdir().unwrap();
        let cache = RemoteImageCache::at(dir.path());
        let url = "https://images.example.org/a.png?w=1200&q=80";
        assert!(cache.lookup(url).await.unwrap().is_none());
        cache.store(url, b"bytes", "image/png").await.unwrap();
        let found = cache.lookup(url).await.unwrap().unwrap();
        assert_eq!(found.bytes, b"bytes");
        assert_eq!(found.mime, "image/png");
        let digest =
            hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b"bytes"));
        // A tampered blob is rejected.
        std::fs::write(dir.path().join("blobs").join(&digest), b"other")
            .unwrap();
        assert!(cache.lookup(url).await.is_err());
    }
}
