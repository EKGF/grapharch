//! One Markdown or SPARQL file of the use case dataset, with its text.
use {
    crate::{
        binding::Binding,
        facts::{ClaimedFile, Format, PROCESSOR, fact},
        vocabulary::query_text,
    },
    anyhow::Result,
    async_fs_io::AsyncFile as File,
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        namespace::term,
        source_file::SourceFile,
        writer::ContributionStream,
    },
    oxrdf::{Literal, NamedNode},
    sha2::{Digest, Sha256},
    std::path::Path,
    tokio::io::AsyncReadExt,
};

/// Most bytes of one companion document that are embedded.
const MAX_TEXT: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompanionKind {
    Markdown,
    Sparql,
}

impl CompanionKind {
    /// The kind of `path` by its extension.
    pub(crate) fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        if extension.eq_ignore_ascii_case("md") {
            Some(Self::Markdown)
        } else if ["rq", "ru", "sparql"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
        {
            Some(Self::Sparql)
        } else {
            None
        }
    }

    fn media_type(self) -> &'static str {
        match self {
            Self::Markdown => "text/markdown",
            Self::Sparql => "application/sparql-query",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown",
            Self::Sparql => "SPARQL",
        }
    }
}

pub(crate) struct CompanionFile {
    file:    ClaimedFile,
    kind:    CompanionKind,
    binding: Binding,
}

impl CompanionFile {
    pub(crate) fn new(
        project: &NamedNode,
        root: &Path,
        file: SourceFile,
        kind: CompanionKind,
        binding: Binding,
    ) -> Result<Self> {
        Ok(Self {
            file: ClaimedFile::new(project, root, file)?,
            kind,
            binding,
        })
    }

    /// The document's text, or why it cannot be embedded.
    async fn text(&self) -> Result<Result<String, &'static str>> {
        let mut bytes = Vec::new(); // bounded: MAX_TEXT and one byte.
        File::open(self.file.file.path())
            .await?
            .take(MAX_TEXT + 1)
            .read_to_end(&mut bytes)
            .await?;
        if bytes.len() as u64 > MAX_TEXT {
            return Ok(Err("is larger than 256 KiB"));
        }
        Ok(String::from_utf8(bytes)
            .map(|text| text.replace("\r\n", "\n"))
            .map_err(|_| "is not UTF-8 text"))
    }

    async fn embed(
        &self,
        stream: &mut ContributionStream,
        text: &str,
    ) -> Result<()> {
        let distribution = self.file.distribution();
        let owners = match &self.binding {
            Binding::Bound(owners) => owners,
            Binding::Unbound | Binding::Ambiguous => return Ok(()),
        };
        let literal = Literal::new_simple_literal(text);
        if self.kind == CompanionKind::Markdown {
            fact(
                stream,
                &distribution,
                term("documentText"),
                literal.clone().into(),
            )
            .await?;
        }
        for owner in owners {
            fact(
                stream,
                owner,
                term("companionFile"),
                distribution.clone().into(),
            )
            .await?;
            if self.kind == CompanionKind::Sparql {
                fact(
                    stream,
                    owner,
                    query_text(),
                    literal.clone().into(),
                )
                .await?;
            }
        }
        Ok(())
    }

    /// What is wrong with the document's place, if anything.
    async fn misplaced(&self, stream: &mut ContributionStream) -> Result<()> {
        let (code, problem, suggestion) = match (self.kind, &self.binding) {
            (_, Binding::Bound(_)) => return Ok(()),
            (CompanionKind::Sparql, _) => {
                (
                    "use-case-query-unbound",
                    "is a query no story implementation names",
                    "Name it with story-impl-sparql:fileName on a story's \
                     implementation, or remove it",
                )
            },
            (CompanionKind::Markdown, Binding::Ambiguous) => {
                (
                    "use-case-document-ambiguous",
                    "could describe several use cases or stories of its \
                     directory",
                    "Name the file after the slug of the use case or story it \
                     describes",
                )
            },
            (CompanionKind::Markdown, Binding::Unbound) => {
                (
                    "use-case-document-unbound",
                    "describes no use case or story of its directory or a \
                     directory above it",
                    "Move it beside the use case or story it describes",
                )
            },
        };
        self.file
            .issue(
                stream,
                code,
                format!("{} {problem}", self.file.relative),
                suggestion,
            )
            .await
    }
}

#[async_trait]
impl Collector for CompanionFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.file.project.as_str(),
            processor: PROCESSOR,
            source:    self.file.file.name(),
            describes: Described::File(self.file.file.clone()),
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let bytes = async_fs_io::metadata(self.file.file.path()).await?.len();
        self.file
            .describe(stream, Format {
                media_type: self.kind.media_type().to_owned(),
                label: self.kind.label().to_owned(),
                bytes,
            })
            .await?;
        self.misplaced(stream).await?;
        let digest = match self.text().await? {
            Ok(text) => {
                self.embed(stream, &text).await?;
                hex::encode(Sha256::digest(text.as_bytes()))
            },
            Err(reason) => {
                self.file
                    .issue(
                        stream,
                        "use-case-document-unreadable",
                        format!(
                            "{} {reason}, so its text is not shown",
                            self.file.relative
                        ),
                        "Save the file as UTF-8 text of at most 256 KiB",
                    )
                    .await?;
                format!("{reason}:{bytes}")
            },
        };
        Ok(format!(
            "use-case-companion-v1:{}:{:?}:{digest}",
            self.file.relative, self.binding
        ))
    }
}
