//! What the pages of the RDF files leave out because a page, or the whole
//! website, can hold no more: each page counts what it omits, each omission
//! is one quality issue, and links to an omitted subject lead to the page
//! that counts it.
use {
    super::{quads::quad, rdf_sources::RdfSource},
    anyhow::Result,
    grapharch_core::{
        dataset::Stage,
        family_limits::{
            LINK_INDEX_ENTRIES,
            PUBLICATION_CONTENT_BYTES,
            PUBLICATION_ENTRIES,
        },
        limits::{PAGE_ANCHORS, PAGE_CONTENT_BYTES},
        site_issue::SiteIssue,
        subject_limit::SubjectLimit,
        writer::GraphWriter,
    },
    oxrdf::NamedNode,
    std::collections::HashSet,
};

/// Room on each page for its summary, its distribution and its headings.
const PAGE_RESERVE: usize = 64 * 1024;
/// Room in the website for everything but the subjects of RDF files.
const WEBSITE_RESERVE: usize = 16 * 1024 * 1024;
/// Fragments of the website for everything but the subjects of RDF files.
const ENTRIES_RESERVE: usize = 4096;
/// Subjects links lead to, shown or omitted: three quarters of the website's
/// link index, which also holds every other fragment's subject.
const LINKED_SUBJECTS: usize = LINK_INDEX_ENTRIES / 4 * 3;

/// What the RDF pages of one website may still hold together.
struct WebsiteBudget {
    bytes:    usize,
    subjects: usize,
}

/// What one page may still hold.
pub(super) struct PageBudget {
    bytes:    usize,
    subjects: usize,
}

impl Default for PageBudget {
    fn default() -> Self {
        Self {
            bytes:    PAGE_CONTENT_BYTES - PAGE_RESERVE,
            subjects: PAGE_ANCHORS,
        }
    }
}

/// The subjects links lead to although a page leaves them out, and its
/// fragment that says so.
struct Omission {
    note:     NamedNode,
    // bounded: LINKED_SUBJECTS over all pages.
    subjects: Vec<NamedNode>,
}

/// The budget and the omissions of one website's RDF pages.
pub(super) struct RdfPageLimits {
    website:   WebsiteBudget,
    // bounded: one per collected RDF file.
    omissions: Vec<Omission>,
    // bounded: one per collected RDF file.
    issues:    Vec<SiteIssue>,
}

impl Default for RdfPageLimits {
    fn default() -> Self {
        Self {
            website:   WebsiteBudget {
                bytes:    PUBLICATION_CONTENT_BYTES as usize - WEBSITE_RESERVE,
                subjects: PUBLICATION_ENTRIES as usize - ENTRIES_RESERVE,
            },
            omissions: Vec::new(),
            issues:    Vec::new(),
        }
    }
}

impl RdfPageLimits {
    /// Take room for a topic of `bytes` on `page`, or name the limit that
    /// has no room for it.
    pub(super) fn admit(
        &mut self,
        page: &mut PageBudget,
        bytes: usize,
    ) -> Result<(), SubjectLimit> {
        if page.subjects == 0 {
            return Err(SubjectLimit::PageSubjects);
        }
        if page.bytes < bytes {
            return Err(SubjectLimit::PageBytes);
        }
        if self.website.subjects == 0 || self.website.bytes < bytes {
            return Err(SubjectLimit::Website);
        }
        page.subjects -= 1;
        page.bytes -= bytes;
        self.website.subjects -= 1;
        self.website.bytes -= bytes;
        Ok(())
    }

    /// Whether `page` has no room for any subject, whatever its size.
    pub(super) fn exhausted(&self, page: &PageBudget) -> Option<SubjectLimit> {
        if page.subjects == 0 {
            Some(SubjectLimit::PageSubjects)
        } else if self.website.subjects == 0 {
            Some(SubjectLimit::Website)
        } else {
            None
        }
    }

    /// The subjects of the RDF pages that links lead to, each page's in page
    /// order: first those their pages can show, then others while the link
    /// index has room. A link to any other subject keeps its IRI.
    pub(super) fn linked<'a>(
        pages: impl Iterator<Item = &'a RdfSource> + Clone,
    ) -> HashSet<NamedNode> {
        pages
            .clone()
            .flat_map(|page| page.documented().take(PAGE_ANCHORS))
            .chain(pages.flat_map(|page| page.documented().skip(PAGE_ANCHORS)))
            .take(LINKED_SUBJECTS)
            .cloned()
            .collect()
    }

    /// Record that the page of `file`, whose fragment `note` says so,
    /// leaves out `omitted` subjects; links lead to those in `linked`.
    pub(super) fn omit(
        &mut self,
        file: &str,
        limit: SubjectLimit,
        shown: usize,
        note: NamedNode,
        omitted: usize,
        linked: impl Iterator<Item = NamedNode>,
    ) {
        self.issues.push(SiteIssue::OmittedSubjects {
            file: file.to_owned(),
            limit,
            shown,
            omitted,
        });
        self.omissions
            .push(Omission { note, subjects: linked.collect() });
    }

    /// One quality issue per page that leaves subjects out.
    pub(super) fn issues(&self) -> &[SiteIssue] { &self.issues }

    /// Let links to the omitted subjects lead to the fragments that count
    /// them.
    pub(super) async fn link(
        &self,
        writer: &GraphWriter,
        project: &NamedNode,
        snapshot: &NamedNode,
    ) -> Result<()> {
        if self.omissions.is_empty() {
            return Ok(());
        }
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                "urn:grapharch:quick-rdf-omitted-subjects",
                project.as_str(),
                snapshot.as_str(),
                Stage::Document,
            )
            .await?;
        let links = self.omissions.iter().flat_map(|omission| {
            omission
                .subjects
                .iter()
                .map(|subject| (&omission.note, subject))
        });
        for (note, subject) in links {
            if let Err(error) = stream
                .write(quad(note, "omittedSubject", subject.clone()))
                .await
            {
                stream.abort().await?;
                return Err(error);
            }
        }
        stream.complete().await
    }
}

#[cfg(test)]
mod tests {
    use super::{PageBudget, RdfPageLimits, SubjectLimit};

    #[test]
    fn each_limit_is_named_and_refuses_without_taking_room() {
        let mut limits = RdfPageLimits::default();
        let mut page = PageBudget { bytes: 10, subjects: 2 };
        assert_eq!(limits.admit(&mut page, 8), Ok(()));
        assert_eq!(
            limits.admit(&mut page, 3),
            Err(SubjectLimit::PageBytes)
        );
        assert_eq!(limits.admit(&mut page, 2), Ok(()));
        assert_eq!(
            limits.admit(&mut page, 0),
            Err(SubjectLimit::PageSubjects)
        );
        limits.website.bytes = 1;
        let mut page = PageBudget::default();
        assert_eq!(
            limits.admit(&mut page, 2),
            Err(SubjectLimit::Website)
        );
        assert_eq!(limits.exhausted(&page), None);
        limits.website.subjects = 0;
        assert_eq!(
            limits.exhausted(&page),
            Some(SubjectLimit::Website)
        );
    }
}
