//! Async entry point for the legacy model's native Typst generator.
use {
    crate::{generator::Generator, model::Model},
    std::{path::PathBuf, sync::Arc},
};

#[derive(Debug)]
pub struct TypstGenerator {
    output_dir: Option<PathBuf>,
    pdf_output: PathBuf,
}

impl TypstGenerator {
    /// Configure retained Typst sources without performing filesystem I/O.
    pub fn new(output_dir: PathBuf, pdf_output: PathBuf) -> Self {
        Self { output_dir: Some(output_dir), pdf_output }
    }

    /// Configure a temporary source tree created when generation starts.
    pub fn with_temp_dir(pdf_output: PathBuf) -> Self {
        Self { output_dir: None, pdf_output }
    }
}

impl Generator for TypstGenerator {
    async fn generate(self, doc_model: Arc<Model>) -> anyhow::Result<()> {
        let temporary = if self.output_dir.is_none() {
            Some(async_fs_io::TempDir::create(std::env::temp_dir()).await?)
        } else {
            None
        };
        let output_dir = self.output_dir.unwrap_or_else(|| {
            temporary
                .as_ref()
                .expect("temporary source tree")
                .path()
                .to_owned()
        });
        async_fs_io::with_blocking_fs(move |filesystem| {
            // The native job owns temporary cleanup even if its awaiter is
            // cancelled.
            let world = super::world::TypstWorld::new(
                filesystem,
                output_dir,
                self.pdf_output,
            );
            let result = world.generate(doc_model);
            let cleanup = temporary
                .map(|directory| filesystem.remove_dir_all(directory.path()))
                .transpose();
            match (result, cleanup) {
                (Ok(()), Ok(_)) => Ok(()),
                (Err(error), Ok(_)) => Err(error),
                (Ok(()), Err(error)) => Err(error.into()),
                (Err(error), Err(cleanup)) => {
                    Err(error.context(format!(
                        "temporary Typst source cleanup also failed: {cleanup}"
                    )))
                },
            }
        })
        .await
    }
}

#[cfg(test)]
mod filesystem_tests {
    use typst::{
        World,
        syntax::{FileId, RootedPath, VirtualPath, VirtualRoot},
    };

    #[tokio::test]
    async fn native_typst_callbacks_reject_oversized_artifacts()
    -> anyhow::Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let mut file =
            async_fs_io::AsyncFile::create(root.path().join("oversized.bin"))
                .await?;
        file.seek(std::io::SeekFrom::Start(
            crate::publication::limits::ARTIFACT_BYTES,
        ))
        .await?;
        file.write_all(b"x").await?;
        file.flush().await?;
        drop(file);
        let path = root.path().to_owned();
        let rejected = async_fs_io::with_blocking_fs(move |filesystem| {
            let world = super::super::world::TypstWorld::new(
                filesystem,
                path.clone(),
                path.join("output.pdf"),
            );
            let id = FileId::new(RootedPath::new(
                VirtualRoot::Project,
                VirtualPath::new("oversized.bin")?,
            ));
            Ok::<_, anyhow::Error>(world.file(id).is_err())
        })
        .await?;
        root.remove().await?;
        assert!(
            rejected,
            "native Typst callback accepted an oversized artifact"
        );
        Ok(())
    }
    #[tokio::test]
    async fn native_typst_compilation_writes_a_pdf_through_the_sdk()
    -> anyhow::Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        async_fs_io::write_bytes(root.path().join("main.typ"), b"#set text(font: \"New Computer Modern\")\n= Native generation\nA streamed filesystem world.").await?;
        let path = root.path().to_owned();
        async_fs_io::with_blocking_fs(move |filesystem| {
            super::super::world::TypstWorld::new(
                filesystem,
                path.clone(),
                path.join("output.pdf"),
            )
            .compile_to_pdf()
        })
        .await?;
        let bytes = async_fs_io::read_bounded(
            root.path().join("output.pdf"),
            crate::publication::limits::ARTIFACT_BYTES as usize,
        )
        .await?;
        root.remove().await?;
        assert!(bytes.starts_with(b"%PDF-"));
        Ok(())
    }
}
