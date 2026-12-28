//! What a run may use of the machine, and what is told when that is not
//! enough.
use {
    super::{
        facts::Refusal,
        machine::{Machine, ThisMachine},
    },
    inference_engine::engine::{EngineError, Limit, RunEnd, ScratchFiles},
    std::{fmt, io, num::NonZeroU64, sync::Arc},
};

/// The machine a run uses, and where it leaves what memory has no room for.
#[derive(Clone)]
pub(crate) struct Resources {
    pub(super) machine:     Arc<dyn Machine>,
    pub(super) scratch:     ScratchFiles,
    /// The facts that are stored between two looks at the free memory. A
    /// graph with fewer inferred facts is never stopped for memory while it
    /// is stored.
    pub(super) check_every: NonZeroU64,
}

impl Resources {
    /// Some tens of megabytes of facts.
    const CHECK_EVERY: NonZeroU64 = NonZeroU64::new(32_768).unwrap();
}

impl Default for Resources {
    fn default() -> Self {
        Self {
            machine:     Arc::new(ThisMachine),
            scratch:     ScratchFiles::System,
            check_every: Self::CHECK_EVERY,
        }
    }
}

/// What was free when a run started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FreeAtStart {
    pub(super) memory: Option<u64>,
    pub(super) disk:   Option<u64>,
}

/// What a run had too little of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shortage {
    /// The facts that were found did not fit into memory.
    Facts,
    /// The engine had no room left in memory, nor for temporary files.
    Work,
}

impl Shortage {
    /// The shortage that ended a run, if one did.
    ///
    /// The engine goes on in memory when the disk is full, so its memory
    /// limit means that it has room in neither.
    pub(super) fn behind<S>(
        end: &Result<RunEnd, EngineError<S, Refusal>>,
    ) -> Option<Self> {
        match end {
            Ok(RunEnd::Limit(Limit::Memory | Limit::Scratch, _)) => {
                Some(Self::Work)
            },
            Err(EngineError::Storage(error)) if is_full(error) => {
                Some(Self::Work)
            },
            Err(EngineError::Evaluation(error)) if is_full(&**error) => {
                Some(Self::Work)
            },
            Err(EngineError::Sink(Refusal::OutOfMemory)) => Some(Self::Facts),
            _ => None,
        }
    }
}

/// Whether `error`, or anything behind it, is a volume without room.
fn is_full(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut next = Some(error);
    while let Some(error) = next {
        next = error.source();
        let Some(error) = error.downcast_ref::<io::Error>() else {
            continue;
        };
        if matches!(
            error.kind(),
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
        ) {
            return true;
        }
        // Its `source` leaves out the error that it wraps itself.
        if let Some(wrapped) = error.get_ref() {
            next = Some(wrapped);
        }
    }
    false
}

/// A run ended because the machine has too little for this graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OutOfResources {
    pub(super) shortage: Shortage,
    /// The inferred facts by then.
    pub(super) found:    u64,
    pub(super) free:     FreeAtStart,
}

impl fmt::Display for OutOfResources {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let memory = Amount(self.free.memory);
        let disk = Amount(self.free.disk);
        let found = self.found;
        match self.shortage {
            Shortage::Facts => {
                write!(
                    formatter,
                    "memory ran out after {found} inferred facts ({memory} \
                     was free when it started"
                )
            },
            Shortage::Work => {
                write!(
                    formatter,
                    "memory and temporary disk space ran out after {found} \
                     inferred facts ({memory} of memory and {disk} of \
                     temporary disk space were free when it started"
                )
            },
        }?;
        formatter.write_str("; how much it needs in total is not known)")
    }
}

impl std::error::Error for OutOfResources {}

/// Bytes for a reader.
struct Amount(Option<u64>);

impl fmt::Display for Amount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        const MIB: u64 = 1 << 20;
        const GIB: u64 = 1 << 30;
        match self.0 {
            None => formatter.write_str("an unknown amount"),
            Some(bytes) if bytes < GIB => {
                write!(formatter, "{} MiB", bytes / MIB)
            },
            Some(bytes) => {
                let tenths = bytes / (GIB / 10);
                write!(formatter, "{}.{} GiB", tenths / 10, tenths % 10)
            },
        }
    }
}
