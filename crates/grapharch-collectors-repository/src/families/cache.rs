//! Listings kept between builds: a rebuild soon after does not ask again, and
//! a build that cannot ask uses the last answer. A listing is kept only after
//! the repositories that the website may not name were left out.
use {
    super::{Listing, OwnRepositories},
    anyhow::Result,
    grapharch_core::repository::forge::ForgeRepository,
    jiff::{SignedDuration, Timestamp},
    serde::{Deserialize, Serialize},
    sha2::{Digest, Sha256},
    std::path::PathBuf,
};

/// Changes when the kept form does.
const FORM: &str = "repository-families-v4";

/// The largest listing kept.
const MAX_BYTES: usize = 32 * 1024 * 1024;

/// How long a listing is used without asking again.
const FRESH: SignedDuration = SignedDuration::from_mins(10);

#[derive(Serialize, Deserialize)]
pub(super) struct KeptListing {
    fetched:            Timestamp,
    pub(super) listing: Listing,
}

impl KeptListing {
    pub(super) fn is_fresh(&self) -> bool {
        let age = Timestamp::now().duration_since(self.fetched);
        age >= SignedDuration::ZERO && age < FRESH
    }
}

/// Where the listing of one owner for one website is kept.
pub(super) struct ListingCache(Option<PathBuf>);

impl ListingCache {
    /// Beside the recorded forge metadata of the running user.
    pub(super) fn user(
        environment: &dyn Fn(&str) -> Option<String>,
        base: &url::Url,
        own: &OwnRepositories,
    ) -> Self {
        let directory = environment("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                environment("HOME")
                    .map(|home| PathBuf::from(home).join(".cache"))
            });
        Self(directory.map(|directory| {
            directory
                .join("grapharch/families")
                .join(format!("{}.json", Self::key(base, own)))
        }))
    }

    /// Two websites share a listing only when they may name the same
    /// repositories.
    pub(super) fn key(base: &url::Url, own: &OwnRepositories) -> String {
        let mut hash = Sha256::new();
        let mut part = |text: &str| {
            hash.update(text.to_ascii_lowercase().as_bytes());
            hash.update([0]);
        };
        part(FORM);
        part(base.as_str());
        part(own.owner.namespace());
        part(&own.root.repository.path());
        part(if own.root.named { "members" } else { "owner" });
        for repositories in [&own.publishing, &own.listed] {
            let mut paths: Vec<String> =
                repositories.iter().map(ForgeRepository::path).collect(); // bounded: `OwnRepositories`.
            paths.sort();
            part(&paths.len().to_string());
            for path in &paths {
                part(path);
            }
        }
        hex::encode(hash.finalize())
    }

    /// The kept listing. One that cannot be read is as good as none.
    pub(super) async fn load(&self) -> Option<KeptListing> {
        let bytes = async_fs_io::read_bounded(self.0.as_ref()?, MAX_BYTES)
            .await
            .ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub(super) async fn store(&self, listing: &Listing) -> Result<()> {
        let Some(path) = &self.0 else {
            return Ok(());
        };
        if let Some(directory) = path.parent() {
            async_fs_io::ensure_dir(directory).await?;
        }
        let kept = serde_json::to_vec(&KeptListing {
            fetched: Timestamp::now(),
            listing: listing.clone(),
        })?;
        async_fs_io::atomic_write(path, kept.as_slice()).await?;
        Ok(())
    }
}
