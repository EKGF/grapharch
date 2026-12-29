//! Why a page documents only some of its file's subjects.
use {
    crate::limits::{PAGE_CONTENT_BYTES, PAGE_SUBJECTS},
    std::fmt,
};

/// The limit at which a page stopped documenting its file's subjects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubjectLimit {
    /// The page has as many subjects as one page may anchor.
    PageSubjects,
    /// The page has as much text as one page may hold.
    PageBytes,
    /// The website's RDF pages together have as much as they may hold.
    Website,
}

impl SubjectLimit {
    /// The stable diagnostic code of the omission.
    pub fn code(self) -> &'static str {
        match self {
            Self::PageSubjects => "rdf-page-too-many-subjects",
            Self::PageBytes => "rdf-page-too-large",
            Self::Website => "rdf-pages-too-large",
        }
    }
}

impl fmt::Display for SubjectLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PageSubjects => {
                write!(
                    formatter,
                    "one page documents at most {PAGE_SUBJECTS}"
                )
            },
            Self::PageBytes => {
                write!(
                    formatter,
                    "one page holds at most {} MiB of text",
                    PAGE_CONTENT_BYTES / (1024 * 1024)
                )
            },
            Self::Website => {
                formatter.write_str(
                    "the RDF pages of this website together hold as much as \
                     one website may",
                )
            },
        }
    }
}
