//! Exchanging a published directory for its new generation, and recovering
//! when a build was interrupted while it did that.
//!
//! The request records what is about to be put in place before anything
//! moves. The backup is named after the random name of the job. So a next
//! build can tell from the three what the interrupted one had done:
//!
//! | Backup | Destination | The interrupted build |
//! | --- | --- | --- |
//! | none | any | had not moved anything, or had finished |
//! | present | none | had set the previous generation aside |
//! | present | the successor | had put the new generation in place |
use {
    super::{
        files::{METADATA_LIMIT, Ticket, held},
        model::PublicationManifest,
        nested::Nested,
    },
    anyhow::{Context, Result, ensure},
    serde::{Deserialize, Serialize},
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
    uuid::Uuid,
};

const MANIFEST: &str = "manifest.yaml";

/// The generation that a job puts in place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Successor {
    /// The published name of the job, as in the manifest.
    pub job:      String,
    /// The SHA-256 digest of the manifest. Two builds with other content can
    /// have the same published name, when something changed that it does not
    /// depend on.
    pub manifest: String,
    /// The destinations of the contained targets, whose outputs move along.
    // bounded: the targets that one website contains.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nested:   Vec<String>,
}

impl Successor {
    /// What the directory `generation` holds.
    fn read(
        filesystem: &async_fs_io::BlockingFs,
        generation: &Path,
        nested: Vec<String>,
    ) -> Result<Self> {
        let bytes = filesystem
            .read_bounded(generation.join(MANIFEST), METADATA_LIMIT as usize)?;
        let manifest: PublicationManifest = grapharch_yaml::from_slice(&bytes)?;
        Ok(Self {
            job: manifest.job,
            manifest: hex::encode(Sha256::digest(&bytes)),
            nested,
        })
    }
}

/// The exchange of the directory at `destination` by the job of `ticket`.
pub(crate) struct Exchange<'a> {
    filesystem:  &'a async_fs_io::BlockingFs,
    destination: &'a Path,
    request:     &'a Path,
    ticket:      &'a Ticket,
    backup:      PathBuf,
}

impl<'a> Exchange<'a> {
    pub(crate) fn new(
        filesystem: &'a async_fs_io::BlockingFs,
        destination: &'a Path,
        request: &'a Path,
        ticket: &'a Ticket,
    ) -> Result<Self> {
        let job = Uuid::parse_str(&ticket.job)?;
        Ok(Self {
            filesystem,
            destination,
            request,
            ticket,
            backup: destination
                .with_file_name(format!(".grapharch-backup-{job}")),
        })
    }

    /// Put `stage` in place of the destination, and keep the outputs of the
    /// contained targets at `nested` in it.
    pub(crate) fn run(&self, stage: &Path, nested: Vec<String>) -> Result<()> {
        let existing = self.replaceable(self.destination, &nested)?;
        let contained = Nested::new(&nested);
        if existing {
            contained.check(self.filesystem, self.destination, stage)?;
        }
        self.announce(stage, &nested)?;
        if existing {
            self.set_aside()?;
        }
        if let Err(error) = self.place(stage) {
            if existing {
                self.filesystem
                    .rename(&self.backup, self.destination)
                    .context(
                        "publication promotion failed and rollback could not \
                         restore the previous output",
                    )?;
            }
            return Err(error);
        }
        if existing {
            contained.carry(self.filesystem, &self.backup, self.destination)?;
            self.clear()?;
        }
        Ok(())
    }

    /// Finish or undo what the job of the ticket was doing when it was
    /// interrupted.
    pub(crate) fn recover(&self, nested: &[String]) -> Result<()> {
        if !self.filesystem.try_exists(&self.backup)? {
            return Ok(());
        }
        if !self.filesystem.try_exists(self.destination)? {
            ensure!(
                self.replaceable(&self.backup, nested)?,
                "interrupted promotion has no owned backup"
            );
            self.filesystem.rename(&self.backup, self.destination)?;
            return Ok(());
        }
        let successor = self.ticket.successor.as_ref();
        ensure!(
            successor.is_some_and(|successor| {
                Successor::read(
                    self.filesystem,
                    self.destination,
                    successor.nested.clone(),
                )
                .is_ok_and(|found| found == *successor)
            }),
            "interrupted publication has inconsistent generation metadata: {} \
             is not the output that was put in place of {}",
            self.destination.display(),
            self.backup.display()
        );
        if let Some(successor) = successor {
            Nested::new(&successor.nested).carry(
                self.filesystem,
                &self.backup,
                self.destination,
            )?;
        }
        self.clear()
    }

    /// Whether `generation` exists. It may be replaced when it is the output
    /// of this target, or has nothing but outputs of contained targets.
    fn replaceable(
        &self,
        generation: &Path,
        nested: &[String],
    ) -> Result<bool> {
        Ok(
            Nested::new(nested).shell(self.filesystem, generation)? ||
                held(self.filesystem, generation, self.ticket, nested)?,
        )
    }

    fn announce(&self, stage: &Path, nested: &[String]) -> Result<()> {
        Ticket {
            successor: Some(Successor::read(
                self.filesystem,
                stage,
                nested.to_vec(),
            )?),
            ..self.ticket.clone()
        }
        .write(self.filesystem, self.request)
    }

    fn set_aside(&self) -> Result<()> {
        Ok(self.filesystem.rename(self.destination, &self.backup)?)
    }

    fn place(&self, stage: &Path) -> Result<()> {
        Ok(self.filesystem.rename(stage, self.destination)?)
    }

    fn clear(&self) -> Result<()> {
        Ok(self.filesystem.remove_dir_all(&self.backup)?)
    }
}

#[cfg(test)]
mod tests;
