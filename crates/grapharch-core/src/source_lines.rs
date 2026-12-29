//! The lines of source files that have certain statements. The graph keeps
//! which file has a statement and not where, so a message that names a line
//! reads the file once more.
use {
    crate::{dataset::Dataset, source_file::SourceRoot},
    anyhow::Result,
    grapharch_rdf_io::{
        MAX_RDF_BYTES,
        rdf::{
            Head,
            ReadBounds,
            SourceSyntax,
            StatementLines,
            WantedStatement,
        },
    },
    std::{
        num::NonZeroUsize,
        path::Path,
        sync::{Arc, Mutex, PoisonError},
    },
};

/// The directories that the source names of a dataset are relative to.
#[derive(Clone, Debug, Default)]
pub(crate) struct SourceRoots(
    // bounded: the repositories of one build.
    Arc<Mutex<Vec<SourceRoot>>>,
);

impl SourceRoots {
    /// Look for files beneath `root` too.
    pub(crate) fn add(&self, root: &SourceRoot) {
        let mut roots = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !roots.contains(root) {
            roots.push(root.clone());
        }
    }

    fn known(&self) -> Vec<SourceRoot> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Dataset {
    /// The line that has each of `wanted` in the source `file`, where that is
    /// certain. A file from somewhere else, or in a syntax without
    /// statements, has none.
    pub async fn lines_of(
        &self,
        file: &str,
        wanted: &[WantedStatement],
    ) -> Result<Vec<Option<u32>>> {
        for root in self.sources().known() {
            let path = root.directory().join(file);
            if let Some(lines) = lines_at(&root, &path, wanted).await? &&
                lines.iter().any(Option::is_some)
            {
                return Ok(lines);
            }
        }
        Ok(vec![None; wanted.len()]) // bounded: `wanted`.
    }
}

async fn lines_at(
    root: &SourceRoot,
    path: &Path,
    wanted: &[WantedStatement],
) -> Result<Option<Vec<Option<u32>>>> {
    let Ok(found) = async_fs_io::metadata(path).await else {
        return Ok(None);
    };
    if !found.is_file() || found.len() > MAX_RDF_BYTES {
        return Ok(None);
    }
    let Some(SourceSyntax::Rdf(syntax)) =
        SourceSyntax::detect(path, &Head::of_file(path).await?)
    else {
        return Ok(None);
    };
    let document =
        async_fs_io::read_bounded(path, MAX_RDF_BYTES as usize).await?;
    let base = root.file(path).base()?;
    let limit =
        NonZeroUsize::new(document.len().max(1)).expect("at least one byte");
    let lines = StatementLines::of(
        &document,
        syntax,
        base.as_str(),
        ReadBounds::for_document(limit),
        wanted,
    )
    .await?;
    Ok(Some(
        lines
            .into_iter()
            .map(|line| line.and_then(|line| u32::try_from(line).ok()))
            .collect(), // bounded: `wanted`.
    ))
}
