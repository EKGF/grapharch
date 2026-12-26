//! Noticing that the sources may have changed.
use {
    anyhow::{Context, Result},
    notify::{
        Config,
        EventKindMask,
        RecommendedWatcher,
        RecursiveMode,
        Watcher,
    },
    std::{path::Path, time::Duration},
    tokio::{
        sync::mpsc,
        time::{Instant, timeout_at},
    },
};

/// Edits closer together than this are one change: an editor writes a file
/// in several steps, and a branch switch touches many files.
const QUIET: Duration = Duration::from_millis(150);
/// The longest a steady stream of edits postpones a build.
const LONGEST: Duration = Duration::from_secs(2);

/// File system notifications beneath the sources. They only say that
/// something may have changed; the source fingerprint decides.
pub(crate) struct Changes {
    edits:    Edits,
    _watcher: RecommendedWatcher,
}

/// The notifications that have not led to a comparison yet.
struct Edits {
    /// Holds at most one pending notification: any number of them ask for
    /// the same single comparison.
    pending: mpsc::Receiver<()>,
    /// Set from the first notification until its comparison is due: the
    /// latest moment for that.
    due_by:  Option<Instant>,
}

impl Changes {
    /// Watch `source`, a directory with everything beneath it, or a file.
    /// What a build writes to `output` is no change. `beside` is a directory
    /// whose own files matter too.
    pub(crate) fn watch(
        source: &Path,
        output: &Path,
        beside: Option<&Path>,
    ) -> Result<Self> {
        let (sender, pending) = mpsc::channel(1);
        let output = output.to_owned();
        let mut watcher = RecommendedWatcher::new(
            move |event: notify::Result<notify::Event>| {
                match event {
                    Ok(event)
                        if !event.paths.is_empty() &&
                            event
                                .paths
                                .iter()
                                .all(|path| path.starts_with(&output)) =>
                    {
                        return;
                    },
                    Ok(_) => {},
                    Err(error) => {
                        tracing::warn!("watching the sources: {error}");
                    },
                }
                // A full channel already announces a change.
                let _ = sender.try_send(());
            },
            Config::default().with_event_kinds(EventKindMask::CORE),
        )
        .context("start watching the sources")?;
        // An editor may replace a file, which ends a watch on the file
        // itself, so a single file is watched through its directory.
        let (path, mode) = if source.is_file() {
            (
                source.parent().context("a file has a directory")?,
                RecursiveMode::NonRecursive,
            )
        } else {
            (source, RecursiveMode::Recursive)
        };
        watcher.watch(path, mode).with_context(|| {
            format!(
                "watch {}; `--no-watch` serves it without watching",
                path.display()
            )
        })?;
        if let Some(beside) = beside &&
            !(mode == RecursiveMode::Recursive && beside.starts_with(path)) &&
            let Err(error) =
                watcher.watch(beside, RecursiveMode::NonRecursive)
        {
            tracing::warn!("watch {}: {error}", beside.display());
        }
        Ok(Self {
            edits:    Edits { pending, due_by: None },
            _watcher: watcher,
        })
    }

    /// Wait for the next change and for the edits around it to end. A wait
    /// that is dropped before then, because a PDF is asked for, leaves the
    /// change for the next one.
    pub(crate) async fn settled(&mut self) -> Result<()> {
        self.edits.settled().await
    }
}

impl Edits {
    async fn settled(&mut self) -> Result<()> {
        let limit = match self.due_by {
            Some(limit) => limit,
            None => {
                self.pending.recv().await.context("the watcher stopped")?;
                *self.due_by.insert(Instant::now() + LONGEST)
            },
        };
        while Instant::now() < limit {
            let quiet = limit.min(Instant::now() + QUIET);
            match timeout_at(quiet, self.pending.recv()).await {
                Ok(change) => change.context("the watcher stopped")?,
                Err(_) => break,
            }
        }
        self.due_by = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use {super::*, tokio::time::timeout};

    #[tokio::test]
    async fn an_interrupted_wait_leaves_the_edit_for_the_next_one() -> Result<()>
    {
        let (sender, pending) = mpsc::channel(1);
        let mut edits = Edits { pending, due_by: None };
        sender.send(()).await?;
        // The wait has taken the notification when it is dropped.
        let interrupted = timeout(QUIET / 10, edits.settled()).await;
        assert!(interrupted.is_err());
        assert!(edits.pending.is_empty());
        timeout(LONGEST * 5, edits.settled()).await??;
        // One edit asks for one comparison.
        assert!(timeout(QUIET * 2, edits.settled()).await.is_err());
        Ok(())
    }
}
