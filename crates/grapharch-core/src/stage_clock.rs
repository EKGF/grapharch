//! Where the time of a build goes, logged at debug level (`-vvv`).
use std::time::Instant;

/// Times consecutive phases of one build. A phase is what happened since the
/// previous lap.
pub struct StageClock {
    lap: Instant,
}

impl StageClock {
    pub fn start() -> Self { Self { lap: Instant::now() } }

    /// End `phase` and start the next one.
    pub fn lap(&mut self, phase: &'static str) {
        let now = Instant::now();
        tracing::debug!(
            phase,
            elapsed_us = (now - self.lap).as_micros() as u64,
            "build phase"
        );
        self.lap = now;
    }
}
