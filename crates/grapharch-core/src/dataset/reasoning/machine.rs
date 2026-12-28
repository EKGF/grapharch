//! What this machine has free.
use sysinfo::{MemoryRefreshKind, System};

/// Bytes of memory that this process can use: those of the machine, or of
/// its container when that allows less.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Memory {
    pub(super) total: u64,
    pub(super) free:  u64,
}

/// What a container allows its processes, and what they use of it.
#[derive(Clone, Copy, Debug)]
pub(super) struct ContainerLimit {
    pub(super) total: u64,
    /// Without cached files, which make room when memory is needed.
    pub(super) used:  u64,
}

impl Memory {
    const MOST_RESERVED: u64 = 1 << 30;
    /// One part in twenty stays free for everything else that runs.
    const RESERVED_SHARE: u64 = 20;

    /// This memory, as far as `limit` allows.
    pub(super) fn within(self, limit: Option<ContainerLimit>) -> Self {
        let Some(limit) = limit else { return self };
        Self {
            total: self.total.min(limit.total),
            free:  self.free.min(limit.total.saturating_sub(limit.used)),
        }
    }

    /// Half of what is free is for the engine. The other half is for the
    /// facts it finds, which are stored while it still runs. With little
    /// memory the engine keeps nearly everything on disk.
    pub(super) fn for_engine(self) -> u64 { self.free / 2 }

    /// Whether so little is free that the machine is in danger.
    pub(super) fn is_short(self) -> bool {
        self.free < (self.total / Self::RESERVED_SHARE).min(Self::MOST_RESERVED)
    }
}

/// Tells what is free. Tests have a machine of their own.
pub(super) trait Machine: Send + Sync {
    /// The memory now, or `None` if the system does not tell.
    fn memory(&self) -> Option<Memory>;

    /// The free bytes of the volume for temporary files, or `None` if the
    /// system does not tell.
    fn temporary_disk(&self) -> Option<u64>;
}

/// The machine that this process runs on.
pub(super) struct ThisMachine;

impl Machine for ThisMachine {
    fn memory(&self) -> Option<Memory> {
        let mut system = System::new().ok()?;
        system
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        let memory = Memory {
            total: system.total_memory(),
            free:  system.available_memory(),
        };
        let limit = system.cgroup_limits().map(|limits| {
            ContainerLimit { total: limits.total_memory, used: limits.rss }
        });
        (memory.total > 0).then(|| memory.within(limit))
    }

    fn temporary_disk(&self) -> Option<u64> {
        fs4::available_space(std::env::temp_dir()).ok()
    }
}
