//! One ontology's original file and the serializations published beside it.
use {
    super::{
        Download,
        DownloadFormat,
        Downloads,
        OntologyDeclarations,
        output::Output,
    },
    anyhow::{Result, ensure},
    grapharch_core::rdf_codec::SourceSyntax,
    iri_rfc3987::Iri,
    std::path::Path,
};

/// The original file of one ontology, as collected.
pub struct OntologySource<'a> {
    pub(crate) bytes:  &'a [u8],
    pub(crate) syntax: SourceSyntax,
    pub(crate) base:   Iri<String>,
    name:              &'a str,
    stem:              &'a str,
}

impl<'a> OntologySource<'a> {
    /// The original `bytes` of the file `name`, collected as `syntax` with
    /// the base IRI `base`, which also scopes its blank nodes.
    pub fn try_new(
        bytes: &'a [u8],
        syntax: SourceSyntax,
        base: &str,
        name: &'a str,
    ) -> Result<Self> {
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        ensure!(
            !stem.is_empty() &&
                !name.contains(['/', '\\']) &&
                name != "." &&
                name != "..",
            "invalid ontology file name {name}"
        );
        Ok(Self {
            bytes,
            syntax,
            base: Iri::parse_owned(base.to_owned()).map_err(
                |(error, base)| anyhow::anyhow!("invalid base {base}: {error}"),
            )?,
            name,
            stem,
        })
    }

    /// Write the original byte for byte and every serialization into
    /// `directory`. A format the source cannot be written in is left out
    /// with its reason; only I/O failures are errors.
    /// The declarations of the other published ontologies type the
    /// entities this one only uses.
    pub async fn publish(
        &self,
        directory: &Path,
        declarations: &OntologyDeclarations,
    ) -> Result<Downloads> {
        let mut downloads = Downloads::default();
        async_fs_io::write_bytes(directory.join(self.name), self.bytes).await?;
        downloads.files.push(Download {
            file:       self.name.to_owned(),
            format:     None,
            media_type: self.syntax.media_type(),
            label:      self.syntax.name(),
        });
        // A format whose file name is the original's is the original.
        // bounded: at most one entry per download format.
        let formats = DownloadFormat::ALL
            .into_iter()
            .filter(|format| {
                format!("{}.{}", self.stem, format.extension()) != self.name
            })
            .collect::<Vec<_>>();
        match self.syntax {
            SourceSyntax::Rdf(_) => {
                // Boxed: the readers' futures are large, and the build runs
                // on a thread with a small stack.
                Box::pin(self.publish_rdf(
                    directory,
                    formats,
                    declarations,
                    &mut downloads,
                ))
                .await?
            },
            SourceSyntax::Owl(_) => {
                Box::pin(self.publish_owl(directory, formats, &mut downloads))
                    .await?
            },
        }
        Ok(downloads)
    }

    /// Open the outputs of `formats`.
    pub(crate) async fn outputs(
        &self,
        directory: &Path,
        formats: Vec<DownloadFormat>,
    ) -> Result<Vec<Output>> {
        // bounded: at most one output per download format.
        let mut outputs = Vec::new();
        for format in formats {
            outputs.push(
                Output::create(directory, self.stem, format, &self.base)
                    .await?,
            );
        }
        Ok(outputs)
    }
}
