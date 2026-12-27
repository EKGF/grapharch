//! A dataset as a file, and back.
mod line_sorter;
mod stable_names;

use {
    self::{line_sorter::LineSorter, stable_names::StableNames},
    super::Dataset,
    anyhow::{Result, ensure},
    async_fs_io::AsyncFile,
    grapharch_rdf_io::rdf::NQuadLines,
    std::{
        cell::RefCell,
        io::{self, BufReader, BufWriter, Seek, SeekFrom, Write},
        path::PathBuf,
    },
    uuid::Uuid,
};

impl Dataset {
    /// Stream a consistent dataset snapshot to N-Quads, atomically replacing
    /// the file. The statements are sorted and the names of contributions do
    /// not depend on the build, so the same content gives the same file.
    pub async fn export(&self, output: PathBuf) -> Result<()> {
        let temporary =
            output.with_extension(format!("{}.tmp", Uuid::new_v4()));
        let file = AsyncFile::create_new(&temporary).await?;
        let dataset = self.clone();
        let result: Result<()> = file
            .with_blocking_io(move |file| {
                dataset.coordinated(|store| {
                    dump_to_writer(store, &mut *file)?;
                    file.sync_all()?;
                    Ok(())
                })
            })
            .await;
        if let Err(error) = result {
            async_fs_io::remove_file(&temporary).await?;
            return Err(error);
        }
        async_fs_io::rename(&temporary, &output).await?;
        Ok(())
    }

    /// Restore a complete exported dataset into an empty store in one
    /// transaction. Existing datasets are rejected rather than merged with
    /// conflicting ownership.
    pub async fn import(&self, input: PathBuf) -> Result<()> {
        let file = AsyncFile::open(input).await?;
        let dataset = self.clone();
        file.with_blocking_io(move |file| {
            dataset.coordinated(|store| {
                ensure!(
                    store.is_empty()?,
                    "dataset import requires an empty store"
                );
                let file = RefCell::new(file);
                store.transaction::<_, io::Error>(|mut transaction| {
                    // Audited blocking boundary: each retry rewinds its reader
                    // and streams parser output directly into the
                    // transaction; no load_from_reader Vec.
                    let mut file =
                        file.try_borrow_mut().map_err(io::Error::other)?;
                    file.seek(SeekFrom::Start(0))?;
                    let mut existing =
                        transaction.quads_for_pattern(None, None, None, None);
                    if existing.next().transpose()?.is_some() {
                        return Err(io::Error::other(
                            "dataset changed before import",
                        ));
                    }
                    drop(existing);
                    for quad in NQuadLines::new(BufReader::new(&mut *file))? {
                        transaction.insert(quad?.as_ref())?;
                    }
                    Ok(())
                })?;
                dataset.visibility.clear();
                Ok(())
            })
        })
        .await
    }
}

fn dump_to_writer<W: Write>(
    store: &super::backend::BackendStore,
    writer: W,
) -> Result<W> {
    let names = StableNames::of(store)?;
    let sorter = store
        .dump_to_writer(LineSorter::default(), |quad| names.rename(quad))?;
    let mut writer = BufWriter::with_capacity(64 * 1024, writer);
    sorter.finish(&mut writer)?;
    Ok(writer.into_inner().map_err(|error| error.into_error())?)
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        oxrdf::{GraphName, Literal, NamedNode, Quad},
    };

    #[test]
    fn dataset_transfer_completes_with_one_blocking_worker() -> Result<()> {
        // The temporary directory's cleanup worker lives on the runtime that
        // created it, so a separate owner runtime outlives the constrained
        // runtime under test and removes the directory afterwards.
        let owner = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let directory = owner
            .block_on(async_fs_io::TempDir::create(std::env::temp_dir()))?;
        let root = directory.path().to_owned();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()?;
        let result = runtime.block_on(async {
            let input = root.join("input.nq");
            async_fs_io::write_bytes(
                &input,
                b"<urn:test:s> <urn:test:p> <urn:test:o> .\n",
            )
            .await?;
            let dataset = Dataset::memory()?;
            let imported = tokio::time::timeout(
                std::time::Duration::from_secs(3),
                dataset.import(input),
            )
            .await;
            let outcome = match imported {
                Ok(Ok(())) => {
                    tokio::time::timeout(
                        std::time::Duration::from_secs(3),
                        dataset.export(root.join("output.nq")),
                    )
                    .await
                },
                failure => failure,
            };
            if matches!(&outcome, Ok(Ok(()))) {
                let exported =
                    async_fs_io::read_bounded(root.join("output.nq"), 1024)
                        .await?;
                assert_eq!(
                    exported,
                    b"<urn:test:s> <urn:test:p> <urn:test:o> .\n"
                );
            }
            Ok::<_, anyhow::Error>(outcome)
        });
        // A failed regression must not hang while dropping the runtime's
        // blocked worker; the test process owns that worker until exit.
        runtime.shutdown_timeout(std::time::Duration::from_millis(100));
        let imported = result?;
        owner.block_on(directory.remove())?;
        imported
            .map_err(|_| anyhow::anyhow!("dataset transfer deadlocked"))??;
        Ok(())
    }

    #[derive(Default)]
    struct CountingWriter {
        calls: usize,
        bytes: usize,
    }
    impl Write for CountingWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.calls += 1;
            self.bytes += bytes.len();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }

    #[test]
    fn large_rdf_literals_are_coalesced_into_bounded_file_writes() -> Result<()>
    {
        let store = super::super::backend::BackendStore::memory()?;
        store.insert(
            Quad::new(
                NamedNode::new("urn:test:asset")?,
                NamedNode::new("urn:test:body")?,
                Literal::new_simple_literal("x".repeat(256 * 1024)),
                GraphName::DefaultGraph,
            )
            .as_ref(),
        )?;
        let output = dump_to_writer(&store, CountingWriter::default())?;
        assert!(output.bytes >= 256 * 1024);
        assert!(
            output.calls <= 8,
            "256 KiB literal required {} file writes",
            output.calls
        );
        Ok(())
    }
    #[test]
    fn errors_flushing_the_final_export_buffer_are_reported() -> Result<()> {
        struct BrokenWriter;
        impl Write for BrokenWriter {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("export sink failed"))
            }

            fn flush(&mut self) -> io::Result<()> { Ok(()) }
        }
        let store = super::super::backend::BackendStore::memory()?;
        store.insert(
            Quad::new(
                NamedNode::new("urn:test:asset")?,
                NamedNode::new("urn:test:body")?,
                Literal::new_simple_literal("small buffered value"),
                GraphName::DefaultGraph,
            )
            .as_ref(),
        )?;
        assert!(dump_to_writer(&store, BrokenWriter).is_err());
        Ok(())
    }
}
