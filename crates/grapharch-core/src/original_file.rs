//! The files whose original bytes a build keeps, as the knowledge graph has
//! them. A package is made of these bytes, so whatever builds one reads them
//! here and never from the source tree.
//!
//! A kept file is a `ga:SourceFile` with a `ga:fileVersion`: the version has
//! the SHA-256 digest and the size of the bytes, and the bytes themselves in
//! ordered base64 chunks. A file that is left out has only its size.
use {
    crate::{dataset::Rows, namespace::term, view::RevisionView},
    anyhow::{Result, bail, ensure},
    base64::{Engine, engine::general_purpose::STANDARD},
    oxrdf::{NamedNode, Term},
    sha2::{Digest, Sha256},
    tokio::io::{AsyncWrite, AsyncWriteExt},
};

/// Most bytes of one file that are kept. A larger file is left out and
/// reported.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// Most bytes of all kept files of one build together, which the graph holds
/// in memory. The files beyond it, in the order of their paths, are left out
/// and reported.
pub const MAX_BUILD_BYTES: u64 = 512 * 1024 * 1024;
/// The bytes of one chunk, which base64 encodes without padding.
pub const CHUNK_BYTES: usize = 48 * 1024;
/// The collector of the original bytes of every file.
pub const PROCESSOR: &str = "urn:grapharch:original-files";
/// The property of a file that gives the size of what is left out.
pub const OMITTED_SIZE: &str = "omittedContentSize";

/// The original bytes of one file, as a collector read them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OriginalContent {
    /// The version of the file that has these bytes.
    pub version: NamedNode,
    /// The number of bytes.
    pub size:    u64,
    /// Their SHA-256 digest, in lowercase hexadecimal.
    pub digest:  String,
}

/// What a build has of the bytes of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Retained {
    /// The bytes, which [`OriginalContent::write_to`] gives back.
    Kept(OriginalContent),
    /// Only the size: the file is larger than [`MAX_FILE_BYTES`], or the
    /// build had no room left for it.
    LeftOut {
        /// The number of bytes of the file.
        size: u64,
    },
}

/// One file of which a build kept the original bytes, or says why not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OriginalFile {
    /// The one identifier of the file.
    pub file:     NamedNode,
    /// The path of the file in its repository, as Git spells it.
    pub path:     String,
    /// Its bytes, or only their number.
    pub retained: Retained,
}

/// The files of a revision whose original bytes were collected, in the order
/// of their paths. They are read one at a time.
pub struct OriginalFiles(Rows);

impl OriginalFiles {
    /// The files of `view`.
    pub async fn read(view: &RevisionView) -> Result<Self> {
        let kept = view.pattern(
            &format!(
                "?file {} ?path ; {} ?version . ?version {} ?size ; {} ?digest",
                term("filePath"),
                term("fileVersion"),
                term("contentSize"),
                term("contentDigest")
            ),
            0,
        );
        let left_out = view.pattern(
            &format!(
                "?file {} ?path ; {} ?omitted",
                term("filePath"),
                term(OMITTED_SIZE)
            ),
            1,
        );
        let rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?file ?path ?version ?size ?digest ?omitted \
                 WHERE {{ {{ {kept} }} UNION {{ {left_out} }} }} ORDER BY \
                 ?path ?file"
            ))
            .await?;
        Ok(Self(rows))
    }

    /// The next file, or none after the last one.
    pub async fn next(&mut self) -> Result<Option<OriginalFile>> {
        let Some(row) = self.0.next().await? else {
            return Ok(None)
        };
        let (Some(Term::NamedNode(file)), Some(Term::Literal(path))) =
            (row.get("file"), row.get("path"))
        else {
            bail!("a collected file needs an identifier and a path")
        };
        let number = |name: &str| -> Result<Option<u64>> {
            match row.get(name) {
                Some(Term::Literal(value)) => Ok(Some(value.value().parse()?)),
                Some(_) => bail!("the {name} of {file} must be a number"),
                None => Ok(None),
            }
        };
        let retained = match (
            row.get("version"),
            number("size")?,
            row.get("digest"),
            number("omitted")?,
        ) {
            (
                Some(Term::NamedNode(version)),
                Some(size),
                Some(Term::Literal(digest)),
                None,
            ) => {
                Retained::Kept(OriginalContent {
                    version: version.clone(),
                    size,
                    digest: digest.value().to_owned(),
                })
            },
            (None, None, None, Some(size)) => Retained::LeftOut { size },
            _ => bail!("the content of {file} is described incompletely"),
        };
        Ok(Some(OriginalFile {
            file: file.clone(),
            path: path.value().to_owned(),
            retained,
        }))
    }

    /// The file at `path` in its repository, if its bytes were collected.
    pub async fn find(
        view: &RevisionView,
        path: &str,
    ) -> Result<Option<OriginalFile>> {
        let mut files = Self::read(view).await?;
        while let Some(file) = files.next().await? {
            if file.path == path {
                return Ok(Some(file));
            }
        }
        Ok(None)
    }
}

impl OriginalContent {
    /// Write the bytes to `output`, one chunk at a time, and fail unless they
    /// have the recorded size and digest.
    pub async fn write_to(
        &self,
        view: &RevisionView,
        output: &mut (impl AsyncWrite + Unpin),
    ) -> Result<()> {
        ensure!(
            self.size <= MAX_FILE_BYTES,
            "{} has more bytes than one file may have",
            self.version
        );
        let pattern = view.pattern(
            &format!(
                "{} {} ?chunk . ?chunk {} ?order ; {} ?data",
                self.version,
                term("chunk"),
                term("order"),
                term("base64")
            ),
            0,
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?order ?data WHERE {{ {pattern} }} ORDER BY \
                 ?order"
            ))
            .await?;
        let mut hash = Sha256::new();
        let mut bytes = 0_u64;
        let mut order = 0_u64;
        while let Some(row) = rows.next().await? {
            let (Term::Literal(position), Term::Literal(data)) =
                (&row["order"], &row["data"])
            else {
                bail!("the chunks of a file need a literal order and data")
            };
            ensure!(
                position.value().parse::<u64>()? == order,
                "the chunks of a file must have consecutive orders"
            );
            ensure!(
                data.value().len() <= 2 * CHUNK_BYTES,
                "a chunk of a file exceeds its byte budget"
            );
            let data = STANDARD.decode(data.value())?;
            bytes += data.len() as u64;
            ensure!(
                bytes <= self.size,
                "{} has more bytes than recorded",
                self.version
            );
            hash.update(&data);
            output.write_all(&data).await?;
            order += 1;
        }
        ensure!(
            bytes == self.size && hex::encode(hash.finalize()) == self.digest,
            "the bytes of {} do not have the recorded size and digest",
            self.version
        );
        output.flush().await?;
        Ok(())
    }
}
