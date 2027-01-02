//! What the pages of the RDF files leave out because a page, or the whole
//! website, can hold no more: each page counts what it omits, each omission
//! is one quality issue, and links to an omitted subject lead to the page
//! that counts it. Things with pages of their own give room first.
//!
//! The pages are written before the rest of the website, whose size is not
//! known then. So each page first takes the subjects that fit when it is
//! alone, and [`RdfPageLimits::settle`] gives room back once everything else
//! is written.
use {
    super::{
        page::{RdfPage, ShownSubject},
        page_fit::PageFit,
        page_measure::PageMeasures,
        page_writer::PageWriter,
        sources::RdfSource,
        thing_texts::WrittenThings,
    },
    anyhow::Result,
    grapharch_core::{
        GeneratedMarkdown,
        dataset::Dataset,
        limits::PAGE_SUBJECTS,
        publication_capacity::PublicationCapacity,
        site_issue::{IssueRecorder, SiteIssue},
        subject_limit::SubjectLimit,
        writer::GraphWriter,
    },
    grapharch_documentors_things::Room,
    oxrdf::NamedNode,
    std::{collections::HashSet, sync::Arc},
};

/// The RDF pages of one website and the room they share.
#[derive(Default)]
pub struct RdfPageLimits {
    capacity: PublicationCapacity,
    /// The stored size of the subjects shown on all pages.
    bytes:    usize,
    /// The fragments of the subjects shown on all pages.
    entries:  usize,
    // bounded: one per collected RDF file.
    pages:    Vec<RdfPage>,
    /// The subjects links lead to, shown or omitted.
    linked:   Arc<HashSet<NamedNode>>,
    /// The subjects no link leads to.
    unlinked: usize,
    /// The things with pages of their own.
    things:   Option<WrittenThings>,
}

impl RdfPageLimits {
    /// The limits of the pages of `sources`. Links lead to each page's
    /// subjects in page order: first those their pages can show, then others
    /// while the link index has room. A link to any other subject keeps its
    /// IRI.
    pub fn new<'a>(
        capacity: PublicationCapacity,
        sources: impl Iterator<Item = &'a RdfSource> + Clone,
    ) -> Self {
        let linked: HashSet<NamedNode> = sources
            .clone()
            .flat_map(|page| page.documented().take(Self::shown_first(page)))
            .chain(sources.clone().flat_map(|page| {
                page.documented().skip(Self::shown_first(page))
            }))
            .take(capacity.links)
            .cloned()
            .collect(); // bounded: the link index.
        // Each subject is documented by one file.
        let subjects: usize =
            sources.map(|page| page.documented().count()).sum();
        Self {
            capacity,
            unlinked: subjects.saturating_sub(linked.len()),
            linked: Arc::new(linked),
            ..Self::default()
        }
    }

    /// How many subjects of a file its pages can show: every term, and the
    /// instances of one page.
    fn shown_first(source: &RdfSource) -> usize {
        source.terms.len() + PAGE_SUBJECTS
    }

    /// The subjects links lead to.
    pub fn linked(&self) -> &Arc<HashSet<NamedNode>> { &self.linked }

    /// The same limits, of pages that are written again.
    pub fn again(&self) -> Self {
        Self {
            capacity: self.capacity,
            linked: self.linked.clone(),
            unlinked: self.unlinked,
            ..Self::default()
        }
    }

    /// Settle the texts about `things` as well.
    pub fn with_things(mut self, things: WrittenThings) -> Self {
        self.things = (things.bytes() > 0).then_some(things);
        self
    }

    /// What the pages written so far leave for the rest of the website.
    pub fn left(&self) -> Room {
        Room {
            bytes:   self.capacity.content_bytes.saturating_sub(self.bytes),
            entries: self.capacity.entries.saturating_sub(self.entries),
        }
    }

    /// Show `subject` on `page`, or name the limit that has no room for it.
    pub(crate) fn admit(
        &mut self,
        page: &mut RdfPage,
        subject: ShownSubject,
    ) -> Result<(), SubjectLimit> {
        if let Some(limit) = self.exhausted(page, subject.instance) {
            return Err(limit);
        }
        if subject.instance && !page.has_instance_room(subject.size) {
            return Err(SubjectLimit::PageBytes);
        }
        if self.bytes + subject.size.stored > self.capacity.content_bytes {
            return Err(SubjectLimit::Website);
        }
        self.bytes += subject.size.stored;
        self.entries += 1;
        page.show(subject);
        Ok(())
    }

    /// Whether there is no room for the next subject of `page`, whatever its
    /// size. Terms can have more pages; instances have one.
    pub(crate) fn exhausted(
        &self,
        page: &RdfPage,
        instance: bool,
    ) -> Option<SubjectLimit> {
        if instance && page.instances_full() {
            Some(SubjectLimit::PageSubjects)
        } else if self.entries >= self.capacity.entries {
            Some(SubjectLimit::Website)
        } else {
            None
        }
    }

    /// Keep `page`, which is written.
    pub(crate) fn keep(&mut self, page: RdfPage) { self.pages.push(page); }

    /// Shorten the texts about things, and then leave out the last subjects
    /// of each page, and of the last pages, that have no room beside the rest
    /// of the website, and report what is left out. Everything the website
    /// shows must have been written.
    pub async fn settle(
        &mut self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        markdown: &dyn GeneratedMarkdown,
    ) -> Result<()> {
        if self.pages.is_empty() && self.things.is_none() {
            return Ok(());
        }
        let mut measures =
            PageMeasures::read(dataset, project, &self.pages).await?;
        let snapshot = dataset
            .snapshot_document_input_for(project.as_str())
            .await?;
        let pages = PageWriter {
            writer,
            project,
            snapshot: &snapshot,
            linked: &self.linked,
        };
        let fit = PageFit::arrange(&mut self.pages, &measures, &self.linked);
        if let Some(things) = &mut self.things {
            let excess = PageFit::bytes(&self.pages, &measures)
                .saturating_sub(self.capacity.content_bytes);
            if excess > 0 {
                let before = things.bytes();
                things
                    .shorten(dataset, writer, project, markdown, excess)
                    .await?;
                measures.bytes -= before.saturating_sub(things.bytes());
            }
        }
        for (page, removed) in fit.cut(
            &mut self.pages,
            &measures,
            self.capacity,
            &self.linked,
        ) {
            for subject in removed {
                pages.remove(dataset, &subject).await?;
            }
            pages.write(&self.pages[page]).await?;
        }
        // bounded: two per collected RDF file, and two for the website.
        let mut issues: Vec<_> = self
            .pages
            .iter()
            .flat_map(|page| {
                page.issues()
                    .into_iter()
                    .map(|issue| (issue, page.home.page.clone()))
            })
            .collect();
        if self.unlinked > 0 {
            issues.push((
                SiteIssue::UnlinkedSubjects {
                    linked:   self.linked.len(),
                    unlinked: self.unlinked,
                },
                project.clone(),
            ));
        }
        if let Some(limit) = self.things.as_ref().and_then(WrittenThings::limit)
        {
            issues.push((SiteIssue::LimitedThings(limit), project.clone()));
        }
        SiteIssue::record(
            IssueRecorder::RdfPageLimits,
            &issues,
            dataset,
            writer,
            project.as_str(),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{
            NamedNode,
            PAGE_SUBJECTS,
            PageFit,
            PageMeasures,
            PublicationCapacity,
            RdfPage,
            RdfPageLimits,
            ShownSubject,
            SiteIssue,
            SubjectLimit,
        },
        crate::{page::PageHome, page_measure::Measure},
        grapharch_core::limits::PAGE_CONTENT_BYTES,
        std::collections::HashSet,
    };

    fn subject(number: usize, bytes: usize) -> ShownSubject {
        ShownSubject {
            subject:  NamedNode::new_unchecked(format!("urn:berth:{number}")),
            label:    format!("Berth {number}"),
            anchor:   format!("term:{number}"),
            size:     bytes.into(),
            instance: true,
        }
    }

    fn fit(
        pages: &mut [RdfPage],
        measures: &PageMeasures,
        capacity: PublicationCapacity,
    ) -> Vec<(usize, Vec<NamedNode>)> {
        PageFit::arrange(pages, measures, &HashSet::new()).cut(
            pages,
            measures,
            capacity,
            &HashSet::new(),
        )
    }

    fn page(name: &str, subjects: usize) -> RdfPage {
        RdfPage::new(
            name.into(),
            PageHome {
                page:    NamedNode::new_unchecked(format!("urn:page:{name}")),
                title:   name.into(),
                route:   format!("{name}/"),
                section: None,
            },
            subjects,
        )
    }

    #[test]
    fn each_limit_is_named_and_refuses_without_taking_room() {
        let mut limits = RdfPageLimits::default();
        let mut full = page("a", 2);
        let half = PAGE_CONTENT_BYTES / 2;
        assert_eq!(limits.admit(&mut full, subject(0, half)), Ok(()));
        assert_eq!(
            limits.admit(&mut full, subject(1, half + 1)),
            Err(SubjectLimit::PageBytes)
        );
        for number in 1..PAGE_SUBJECTS {
            assert_eq!(
                limits.admit(&mut full, subject(number, 1)),
                Ok(())
            );
        }
        assert_eq!(
            limits.exhausted(&full, true),
            Some(SubjectLimit::PageSubjects)
        );
        let mut next = page("b", 2);
        assert_eq!(limits.exhausted(&next, true), None);
        limits.capacity.content_bytes = limits.bytes + 1;
        assert_eq!(limits.left().bytes, 1);
        assert_eq!(limits.again().left().bytes, limits.bytes + 1);
        assert_eq!(
            limits.admit(&mut next, subject(5000, 2)),
            Err(SubjectLimit::Website)
        );
        limits.capacity.entries = limits.entries;
        assert_eq!(
            limits.exhausted(&next, true),
            Some(SubjectLimit::Website)
        );
    }

    #[test]
    fn only_what_the_rest_of_the_website_needs_is_left_out() {
        let capacity = PublicationCapacity {
            content_bytes: PAGE_CONTENT_BYTES * 2,
            ..PublicationCapacity::default()
        };
        let quarter = PAGE_CONTENT_BYTES / 4;
        let mut pages = [page("a", 4), page("b", 4)];
        for page in &mut pages {
            for number in 0..4 {
                // The heading of the instances also takes room.
                page.show(subject(number, quarter - 32));
            }
        }
        let mut measures = PageMeasures::default();
        assert!(fit(&mut pages, &measures, capacity).is_empty());
        measures.add(&pages[0].home.page.clone(), Measure {
            size:    1000.into(),
            anchors: 0,
        });
        let changed = fit(&mut pages, &measures, capacity);
        assert_eq!(changed.len(), 1);
        assert_eq!((changed[0].0, changed[0].1.len()), (0, 1));
        measures.add(
            &NamedNode::new_unchecked("urn:page:other"),
            Measure {
                size:    (PAGE_CONTENT_BYTES / 2).into(),
                anchors: 0,
            },
        );
        let changed = fit(&mut pages, &measures, capacity);
        // The last page gives the room.
        assert_eq!((changed[0].0, changed[0].1.len()), (1, 2));
        assert!(!pages[1].issues().is_empty());
    }

    #[test]
    fn a_page_names_the_limit_that_decides_what_it_shows() {
        let capacity = PublicationCapacity {
            entries: 1,
            ..PublicationCapacity::default()
        };
        let mut pages = [page("a", 0)];
        for number in 0..3 {
            pages[0]
                .show(ShownSubject { instance: false, ..subject(number, 1) });
        }
        pages[0].leave_out(
            SubjectLimit::PageSubjects,
            std::iter::once(NamedNode::new_unchecked("urn:berth:3")),
        );
        fit(&mut pages, &PageMeasures::default(), capacity);
        assert!(matches!(pages[0].issues()[..], [
            SiteIssue::OmittedSubjects { limit: SubjectLimit::Website, .. }
        ]));
    }
}
