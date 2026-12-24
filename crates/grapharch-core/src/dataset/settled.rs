//! What is known of a store until it is written again.
//!
//! Every stage pins the contributions it reads, and most of those snapshots
//! follow one another without a write between them.
use {
    oxrdf::NamedNode,
    std::{
        collections::HashMap,
        sync::{Arc, Mutex, MutexGuard, PoisonError},
    },
};

/// Counts the writes of one store.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct WriteCount(u64);

#[derive(Default)]
struct State {
    writes:    WriteCount,
    // bounded: the few snapshot filters each project uses.
    snapshots: HashMap<String, NamedNode>,
    // bounded: the projects of one dataset.
    reasoned:  HashMap<String, WriteCount>,
}

/// Answers that hold until the next write.
#[derive(Clone, Default)]
pub(super) struct Settled(Arc<Mutex<State>>);

impl Settled {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The store may have been written.
    pub(super) fn wrote(&self) {
        let mut state = self.state();
        state.writes.0 += 1;
        state.snapshots.clear();
    }

    pub(super) fn writes(&self) -> WriteCount { self.state().writes }

    /// The snapshot already pinned for `filter`, when no contribution
    /// changed since.
    pub(super) fn snapshot(&self, filter: &str) -> Option<NamedNode> {
        self.state().snapshots.get(filter).cloned()
    }

    pub(super) fn pinned(&self, filter: String, snapshot: NamedNode) {
        self.state().snapshots.insert(filter, snapshot);
    }

    /// Whether `project`'s inference was found current after the last write.
    pub(super) fn is_reasoned(&self, project: &str) -> bool {
        let state = self.state();
        state.reasoned.get(project) == Some(&state.writes)
    }

    /// `project`'s inference was current at `at`.
    pub(super) fn reasoned(&self, project: &str, at: WriteCount) {
        self.state().reasoned.insert(project.to_owned(), at);
    }
}
