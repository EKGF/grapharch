//! One process at a time writes to an output directory.
use {
    anyhow::{Result, bail},
    async_fs_io::{ExclusiveLock, FsError},
    std::path::{Path, PathBuf},
};

const LOCK: &str = "lock";
/// Where the holder of the lock serves the output. Not the lock itself,
/// which Windows lets no other process read.
const ADDRESS: &str = "address";
/// Longer than any address of a preview.
const ADDRESS_BYTES: usize = 1024;

/// The lock on an output directory. The operating system releases it when
/// the process ends, however it ends.
pub(super) struct Lease {
    address: PathBuf,
    _lock:   ExclusiveLock,
}

impl Lease {
    /// Lock the output directory `root`, whose own files are in `own`.
    pub(super) async fn acquire(own: &Path, root: &Path) -> Result<Self> {
        let address = own.join(ADDRESS);
        match async_fs_io::acquire_exclusive_lock(own.join(LOCK)).await {
            Ok(lock) => {
                async_fs_io::remove_if_exists(&address).await?;
                Ok(Self { address, _lock: lock })
            },
            Err(error) if Self::held(&error) => {
                let address = async_fs_io::read_string_bounded_if_exists(
                    &address,
                    ADDRESS_BYTES,
                )
                .await?;
                match address {
                    Some(address) => {
                        bail!(
                            "`grapharch serve` already runs at {address} and \
                             writes to {}; open that address, stop it with \
                             Ctrl-C, or choose another directory with --output",
                            root.display()
                        )
                    },
                    None => {
                        bail!(
                            "another GraphArch process is writing to {}; wait \
                             until it ends, or choose another directory with \
                             --output",
                            root.display()
                        )
                    },
                }
            },
            Err(error) => Err(error.into()),
        }
    }

    /// Tell a process that finds the lock taken where the output is served.
    pub(super) async fn announce(&self, url: &str) -> Result<()> {
        Ok(async_fs_io::atomic_write_string(&self.address, url).await?)
    }

    /// Whether `error` says that another process has the lock.
    fn held(error: &FsError) -> bool {
        const WINDOWS_LOCK_VIOLATION: i32 = 33;
        error.kind() == Some(std::io::ErrorKind::WouldBlock) ||
            (cfg!(windows) &&
                error.raw_os_error() == Some(WINDOWS_LOCK_VIOLATION))
    }
}
