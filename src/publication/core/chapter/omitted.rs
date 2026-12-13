//! The built-in chapters a website profile omits with `ga:omitChapter`.
use {
    super::ChapterIri,
    crate::publication::core::view::RevisionView,
    anyhow::Result,
    oxrdf::{NamedNode, Term},
    std::collections::BTreeSet,
};

/// The built-in chapters a profile can omit. Specs and Project follow
/// from the publication definitions and the project home page instead.
const OMITTABLE: [&str; 4] = [
    "DocumentationChapter",
    "CodeChapter",
    "DataChapter",
    "RepositoryChapter",
];

/// The chapters one website profile omits. Every built-in chapter is
/// shown unless its profile omits it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OmittedChapters {
    // bounded: the four omittable chapters.
    chapters: BTreeSet<ChapterIri>,
}

/// A `ga:omitChapter` value that names no omittable chapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InvalidOmission(pub(crate) String);

impl OmittedChapters {
    /// Read the omissions of `profile`, if it has one, with each value that
    /// names no omittable chapter, which is ignored.
    pub(crate) async fn read(
        view: &RevisionView,
        profile: Option<&NamedNode>,
    ) -> Result<(Self, Vec<InvalidOmission>)> {
        let mut omitted = Self::default();
        let mut invalid = Vec::new(); // bounded: the profile's omitChapter values.
        let Some(profile) = profile else {
            return Ok((omitted, invalid));
        };
        let mut rows = view.objects(profile, "omitChapter").await?;
        while let Some(row) = rows.next().await? {
            match &row["value"] {
                Term::NamedNode(chapter) if Self::omittable(chapter) => {
                    omitted.chapters.insert(ChapterIri::new(chapter.clone()));
                },
                other => invalid.push(InvalidOmission(other.to_string())),
            }
        }
        Ok((omitted, invalid))
    }

    /// The omissions of a website target's profile.
    pub(crate) async fn of_target(
        view: &RevisionView,
        target: &NamedNode,
    ) -> Result<(Self, Vec<InvalidOmission>)> {
        let profile = match view.optional(target, "profile").await? {
            Some(Term::NamedNode(profile)) => Some(profile),
            _ => None,
        };
        Self::read(view, profile.as_ref()).await
    }

    fn omittable(chapter: &NamedNode) -> bool {
        OMITTABLE.iter().any(|local| {
            crate::publication::core::namespace::term(local) == *chapter
        })
    }

    /// Whether the profile shows `chapter`.
    pub(crate) fn shows(&self, chapter: &ChapterIri) -> bool {
        !self.chapters.contains(chapter)
    }
}
