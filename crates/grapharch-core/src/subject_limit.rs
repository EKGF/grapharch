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
    /// What an author can do about the subjects that the limit leaves out.
    /// The file may be a copy that must stay as it is.
    pub(crate) fn suggestion(self) -> &'static str {
        match self {
            // The terms of a file have as many pages as they need.
            Self::PageSubjects | Self::PageBytes => {
                "Let these things have pages of their own: remove the \
                 ga:omitOutput that leaves them out or, if the website has no \
                 room for them, publish parts of the repository as websites of \
                 their own. If no reader needs the file, leave it out with \
                 ga:excludeSourcePath"
            },
            Self::Website => {
                "Publish parts of the repository as websites of their own, or \
                 leave files that no reader needs out with \
                 ga:excludeSourcePath or ga:excludeSourcePattern"
            },
        }
    }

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

#[cfg(test)]
mod tests {
    use {
        super::SubjectLimit,
        crate::site_issue::SiteIssue,
    };

    #[test]
    fn an_issue_counts_the_subjects_with_pages_of_their_own() {
        let issue = SiteIssue::OmittedSubjects {
            file:    "berths.ttl".into(),
            limit:   SubjectLimit::PageBytes,
            shown:   3,
            omitted: 2,
            listed:  40,
        };
        assert_eq!(
            issue.to_string(),
            "berths.ttl has 45 subjects; 40 have pages of their own, 3 are \
             documented and 2 are not, because one page holds at most 1 MiB \
             of text"
        );
    }

    #[test]
    fn no_advice_asks_to_change_the_file() {
        for limit in [
            SubjectLimit::PageSubjects,
            SubjectLimit::PageBytes,
            SubjectLimit::Website,
        ] {
            assert!(!limit.suggestion().contains("Split"));
        }
    }
}
