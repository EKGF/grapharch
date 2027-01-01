//! What the frontmatter of one authored page says of its use case.
use {
    super::paths,
    anyhow::{Context, Result, ensure},
    grapharch_collector_support::source::FileInput,
    serde::Deserialize,
};

/// How one use case refers to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Relation {
    PartOf,
    UsedIn,
}

impl Relation {
    /// The property of the use case ontology.
    pub(super) fn property(self) -> &'static str {
        match self {
            Self::PartOf => "partOf",
            Self::UsedIn => "usedIn",
        }
    }

    pub(super) fn field(self) -> &'static str {
        match self {
            Self::PartOf => "is-part-of",
            Self::UsedIn => "is-used-in",
        }
    }

    pub(super) fn words(self) -> &'static str {
        match self {
            Self::PartOf => "part of",
            Self::UsedIn => "used in",
        }
    }

    /// The kind of issue when the other use case is not there.
    pub(super) fn unknown(self) -> &'static str {
        match self {
            Self::PartOf => "use-case-unknown-parent",
            Self::UsedIn => "use-case-unknown-dependency",
        }
    }
}

#[derive(Deserialize)]
struct Frontmatter {
    title:   String,
    summary: String,
    #[serde(rename = "is-part-of")]
    parent:  Option<Vec<String>>,
    #[serde(default, rename = "is-used-in")]
    usage:   Vec<String>,
    ekgid:   Option<String>,
}

/// Valid metadata, whose references are identities in the subtree.
pub(super) struct Metadata {
    pub(super) title:   String,
    pub(super) summary: String,
    /// At most one.
    pub(super) parent:  Vec<String>,
    // bounded: 64.
    pub(super) usage:   Vec<String>,
    /// The identifier of the use case as the page states it.
    pub(super) ekgid:   Option<String>,
}

impl Metadata {
    /// The metadata of the use case `id` in `input`, and the revision of the
    /// file.
    pub(super) async fn read(
        input: &FileInput,
        id: &str,
    ) -> Result<(Self, String)> {
        let (source, revision) = input.authored().await?;
        let normalized = source.replace("\r\n", "\n");
        let rest = normalized
            .strip_prefix("---\n")
            .context("authored use case requires frontmatter")?;
        let (frontmatter, _) = rest
            .split_once("\n---\n")
            .context("unterminated use-case frontmatter")?;
        Ok((
            Self::checked(grapharch_yaml::from_str(frontmatter)?, id)?,
            revision.to_string(),
        ))
    }

    fn checked(frontmatter: Frontmatter, id: &str) -> Result<Self> {
        let Frontmatter { title, summary, parent, usage, ekgid } = frontmatter;
        ensure!(
            !title.trim().is_empty() && title.len() <= 160,
            "use-case title must contain 1–160 bytes"
        );
        ensure!(
            !summary.trim().is_empty() && summary.len() <= 64 * 1024,
            "use-case summary must contain 1–65536 bytes"
        );
        let parent = parent.unwrap_or_else(|| {
            if id.contains('/') {
                vec!["..".into()]
            } else {
                Vec::new()
            }
        });
        ensure!(
            parent.len() <= 1 && usage.len() <= 64,
            "use case permits one ownership parent and 64 reuse relationships"
        );
        let resolved = |references: &[String], relation: Relation| {
            references
                .iter()
                .map(|reference| {
                    paths::resolve(id, reference).with_context(|| {
                        format!("{}: {reference}", relation.field())
                    })
                })
                .collect::<Result<Vec<_>>>() // bounded: the references.
        };
        let parent = resolved(&parent, Relation::PartOf)?;
        let usage = resolved(&usage, Relation::UsedIn)?;
        ensure!(
            usage.iter().all(|target| target != id),
            "is-used-in: a use case cannot be used in itself"
        );
        Ok(Self { title, summary, parent, usage, ekgid })
    }

    pub(super) fn targets(&self, relation: Relation) -> &[String] {
        match relation {
            Relation::PartOf => &self.parent,
            Relation::UsedIn => &self.usage,
        }
    }

    pub(super) fn targets_mut(
        &mut self,
        relation: Relation,
    ) -> &mut Vec<String> {
        match relation {
            Relation::PartOf => &mut self.parent,
            Relation::UsedIn => &mut self.usage,
        }
    }
}
