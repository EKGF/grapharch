//! Fetched remote images kept by content hash, with their provenance: the
//! source URL, fetch date, digest and content type. An offline build reads
//! only this cache, so its PDF is complete without the network.
//!
//! Layout: `<dir>/blobs/<sha256>` holds the bytes and
//! `<dir>/sources/<sha256 of URL>.nt` the provenance as N-Triples.
use {
    crate::rfc3339::Rfc3339,
    anyhow::{Result, bail, ensure},
    grapharch_rdf_io::rdf::{DatasetWriter, Prefixes, RdfDocument, RdfSyntax},
    jiff::Timestamp,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::{ffi::OsString, path::PathBuf},
};

const DCT: &str = "http://purl.org/dc/terms/";
const PROV_DERIVED: &str = "http://www.w3.org/ns/prov#wasDerivedFrom";
const DIGEST: &str = "https://ekgf.org/ontology/grapharch#contentDigest";

/// The directory of everything a build keeps for the running user:
/// `GRAPHARCH_CACHE_DIR`, else `$XDG_CACHE_HOME/grapharch`, else
/// `~/.cache/grapharch`, else (Windows, which sets no `HOME`)
/// `%LOCALAPPDATA%\grapharch`.
pub(crate) fn cache_base(
    environment: &dyn Fn(&str) -> Option<OsString>,
) -> Result<PathBuf> {
    Ok(
        if let Some(dir) = environment("GRAPHARCH_CACHE_DIR") {
            PathBuf::from(dir)
        } else if let Some(dir) = environment("XDG_CACHE_HOME") {
            PathBuf::from(dir).join("grapharch")
        } else if let Some(home) = environment("HOME") {
            PathBuf::from(home).join(".cache").join("grapharch")
        } else if let Some(dir) = environment("LOCALAPPDATA") {
            PathBuf::from(dir).join("grapharch")
        } else {
            bail!(
                "neither HOME nor LOCALAPPDATA is set; set GRAPHARCH_CACHE_DIR"
            )
        },
    )
}

/// What a build keeps for the running user, located from the process
/// environment.
pub fn user_cache() -> Result<PathBuf> {
    cache_base(&|name| std::env::var_os(name))
}

/// One cached image.
#[derive(Clone, Debug)]
pub struct CachedImage {
    pub bytes:   Vec<u8>,
    pub mime:    String,
    pub fetched: Timestamp,
}

#[derive(Clone, Debug)]
pub struct RemoteImageCache {
    dir: PathBuf,
}

impl RemoteImageCache {
    /// The cache of the running user, located from the process environment.
    pub fn user() -> Result<Self> {
        Self::from_environment(&|name| std::env::var_os(name))
    }

    fn from_environment(
        environment: &dyn Fn(&str) -> Option<OsString>,
    ) -> Result<Self> {
        Ok(Self::at(
            cache_base(environment)?.join("remote-images"),
        ))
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
    pub async fn lookup(&self, url: &str) -> Result<Option<CachedImage>> {
        let record = self.record(url);
        let Some(text) = async_fs_io::read_string_bounded_if_exists(
            &record,
            grapharch_rdf_io::MAX_RDF_BYTES.try_into()?,
        )
        .await?
        else {
            return Ok(None);
        };
        let (mut mime, mut digest, mut fetched) = (None, None, None);
        let mut statements = RdfDocument::new(
            text.as_bytes(),
            RdfSyntax::NTriples,
            "urn:grapharch:remote-image",
        )
        .reader()?;
        while let Some(triple) = statements.next_quad().await? {
            let Term::Literal(value) = &triple.object else {
                continue;
            };
            match triple.predicate.as_str() {
                p if p == format!("{DCT}format") => {
                    mime = Some(value.value().to_owned())
                },
                p if p == DIGEST => digest = Some(value.value().to_owned()),
                p if p == format!("{DCT}created") => {
                    fetched = Some(Timestamp::parse_rfc3339(value.value())?);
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
        let bytes = async_fs_io::read_bounded(
            self.blob(&digest),
            crate::image_assets::MAX_IMAGE_BYTES,
        )
        .await?;
        ensure!(
            hex::encode(Sha256::digest(&bytes)) == digest,
            "cached remote image {url} does not match its digest"
        );
        Ok(Some(CachedImage { bytes, mime, fetched }))
    }

    /// Keep `bytes` fetched from `url` now.
    pub async fn store(
        &self,
        url: &str,
        bytes: &[u8],
        mime: &str,
    ) -> Result<CachedImage> {
        let digest = hex::encode(Sha256::digest(bytes));
        let fetched = Timestamp::now();
        async_fs_io::ensure_dir(self.dir.join("blobs")).await?;
        async_fs_io::ensure_dir(self.dir.join("sources")).await?;
        async_fs_io::atomic_write(self.blob(&digest), bytes).await?;
        let subject = NamedNode::new(format!("urn:sha256:{digest}"))?;
        // bounded: the four statements of one record.
        let mut writer = DatasetWriter::new(
            Vec::new(),
            RdfSyntax::NTriples,
            &Prefixes::default(),
        )
        .await?;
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
            writer
                .write(&Quad::new(
                    subject.clone(),
                    NamedNode::new(predicate)?,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        let record = writer.finish().await?;
        async_fs_io::atomic_write(self.record(url), record.as_slice()).await?;
        Ok(CachedImage {
            bytes: bytes.to_vec(),
            mime: mime.to_owned(),
            fetched,
        })
    }
}

#[cfg(test)]
mod tests {
    use {super::RemoteImageCache, std::ffi::OsString};

    fn environment(
        variables: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<OsString> {
        move |name| {
            variables
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    fn windows_users_without_home_cache_under_local_app_data() {
        let cache = RemoteImageCache::from_environment(&environment(&[(
            "LOCALAPPDATA",
            r"C:\Users\runner\AppData\Local",
        )]))
        .unwrap();
        assert_eq!(
            cache.dir,
            std::path::PathBuf::from(r"C:\Users\runner\AppData\Local")
                .join("grapharch")
                .join("remote-images")
        );
    }

    #[test]
    fn home_caches_under_dot_cache_and_overrides_win() {
        let home = RemoteImageCache::from_environment(&environment(&[
            ("HOME", "/home/user"),
            ("LOCALAPPDATA", "/ignored"),
        ]))
        .unwrap();
        assert_eq!(
            home.dir,
            std::path::PathBuf::from(
                "/home/user/.cache/grapharch/remote-images"
            )
        );
        let explicit = RemoteImageCache::from_environment(&environment(&[
            ("GRAPHARCH_CACHE_DIR", "/explicit"),
            ("HOME", "/home/user"),
        ]))
        .unwrap();
        assert_eq!(
            explicit.dir,
            std::path::PathBuf::from("/explicit/remote-images")
        );
        assert!(RemoteImageCache::from_environment(&environment(&[])).is_err());
    }

    #[tokio::test]
    async fn oversized_cached_images_are_rejected_while_reading()
    -> anyhow::Result<()> {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let cache = RemoteImageCache::at(directory.path());
        let url = "https://images.example.test/oversized.png";
        cache.store(url, b"small", "image/png").await?;
        let digest =
            hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b"small"));
        // bounded: one byte beyond the existing single-image budget.
        let bytes = vec![0; crate::image_assets::MAX_IMAGE_BYTES + 1];
        async_fs_io::write_bytes(cache.blob(&digest), &bytes).await?;
        let error = cache.lookup(url).await.unwrap_err();
        directory.remove().await?;
        assert!(
            matches!(
                error.downcast_ref::<async_fs_io::FsError>(),
                Some(async_fs_io::FsError::InvalidRequest(_))
            ),
            "{error:#}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn oversized_cache_records_are_rejected_while_reading()
    -> anyhow::Result<()> {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let cache = RemoteImageCache::at(directory.path());
        let url = "https://images.example.test/record.png";
        cache.store(url, b"small", "image/png").await?;
        // bounded: one byte beyond the existing RDF input budget.
        let bytes = vec![b' '; grapharch_rdf_io::MAX_RDF_BYTES as usize + 1];
        async_fs_io::write_bytes(cache.record(url), &bytes).await?;
        let error = cache.lookup(url).await.unwrap_err();
        directory.remove().await?;
        assert!(
            matches!(
                error.downcast_ref::<async_fs_io::FsError>(),
                Some(async_fs_io::FsError::InvalidRequest(_))
            ),
            "{error:#}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn concurrent_writers_can_store_the_same_image() -> anyhow::Result<()>
    {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let cache = RemoteImageCache::at(directory.path());
        let url = "https://images.example.test/concurrent.png";
        let mut writers = tokio::task::JoinSet::new();
        // bounded: sixteen concurrent writers for one small cache entry.
        for _ in 0..16 {
            let cache = cache.clone();
            writers.spawn(async move {
                cache
                    .store(url, b"cached bytes", "image/png")
                    .await
                    .map(|_| ())
            });
        }
        // bounded: at most one error per fixture writer.
        let mut failures = Vec::new();
        while let Some(result) = writers.join_next().await {
            if let Err(error) = result? {
                failures.push(error.to_string());
            }
        }
        let stored = cache.lookup(url).await?;
        directory.remove().await?;
        assert!(
            failures.is_empty(),
            "concurrent cache writes failed: {failures:?}"
        );
        assert_eq!(stored.unwrap().bytes, b"cached bytes");
        Ok(())
    }

    #[tokio::test]
    async fn stored_images_return_with_their_provenance() {
        let dir = async_fs_io::TempDir::create(std::env::temp_dir())
            .await
            .unwrap();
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
        async_fs_io::write_bytes(
            dir.path().join("blobs").join(&digest),
            b"other",
        )
        .await
        .unwrap();
        assert!(cache.lookup(url).await.is_err());
        dir.remove().await.unwrap();
    }
}
