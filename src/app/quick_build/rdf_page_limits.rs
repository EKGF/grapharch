//! What the pages of the RDF files leave out because a page, or the whole
//! website, can hold no more: each page counts what it omits, each omission
//! is one quality issue, and links to an omitted subject lead to the page
//! that counts it.
//!
//! The pages are written before the rest of the website, whose size is not
//! known then. So each page first takes the subjects that fit when it is
//! alone, and [`RdfPageLimits::settle`] gives room back once everything else
//! is written.
use {
    super::{
        page_measure::PageMeasures,
        rdf_page::{RdfPage, ShownSubject},
        rdf_page_writer::PageWriter,
        rdf_sources::RdfSource,
    },
    anyhow::Result,
    grapharch_core::{
        dataset::Dataset,
        limits::PAGE_SUBJECTS,
        publication_capacity::PublicationCapacity,
        site_issue::{IssueRecorder, SiteIssue},
        subject_limit::SubjectLimit,
        writer::GraphWriter,
    },
    oxrdf::NamedNode,
    std::{collections::HashSet, sync::Arc},
};

/// The RDF pages of one website and the room they share.
#[derive(Debug, Default)]
pub(crate) struct RdfPageLimits {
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
}

impl RdfPageLimits {
    /// The limits of the pages of `sources`. Links lead to each page's
    /// subjects in page order: first those their pages can show, then others
    /// while the link index has room. A link to any other subject keeps its
    /// IRI.
    pub(super) fn new<'a>(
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
    pub(super) fn linked(&self) -> &Arc<HashSet<NamedNode>> { &self.linked }

    /// The bytes of Markdown that the pages written so far leave for the rest
    /// of the website.
    pub(super) fn left(&self) -> usize {
        self.capacity.content_bytes.saturating_sub(self.bytes)
    }

    /// Show `subject` on `page`, or name the limit that has no room for it.
    pub(super) fn admit(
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
    pub(super) fn exhausted(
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
    pub(super) fn keep(&mut self, page: RdfPage) { self.pages.push(page); }

    /// Leave out the last subjects of each page, and of the last pages, that
    /// have no room beside the rest of the website, and report every page
    /// that leaves subjects out. Everything the website shows must have been
    /// written.
    pub(crate) async fn settle(
        &mut self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
    ) -> Result<()> {
        if self.pages.is_empty() {
            return Ok(());
        }
        let measures =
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
        for (page, removed) in Self::fit(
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
        // bounded: two per collected RDF file, and one for the website.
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
        SiteIssue::record(
            IssueRecorder::RdfPageLimits,
            &issues,
            dataset,
            writer,
            project.as_str(),
        )
        .await
    }

    /// Leave out what has no room, and return the index of each changed page
    /// with the subjects it no longer shows.
    fn fit(
        pages: &mut [RdfPage],
        measures: &PageMeasures,
        capacity: PublicationCapacity,
        linked: &HashSet<NamedNode>,
    ) -> Vec<(usize, Vec<NamedNode>)> {
        // bounded: one per page, with the page's subjects.
        let mut removed: Vec<Vec<NamedNode>> = vec![Vec::new(); pages.len()];
        let mut changed = vec![false; pages.len()]; // bounded: one per page.
        for ((page, removed), changed) in
            pages.iter_mut().zip(&mut removed).zip(&mut changed)
        {
            let before = page.parts().clone();
            removed
                .extend(page.arrange(measures.page(&page.home.page), linked));
            *changed = page.parts().is_divided() || *page.parts() != before;
        }
        let mut bytes = measures.bytes +
            pages.iter().map(|page| page.size().stored).sum::<usize>();
        let mut entries = measures.entries +
            pages.iter().map(RdfPage::entries).sum::<usize>();
        for (page, removed) in pages.iter_mut().zip(&mut removed).rev() {
            let kept = page.subjects();
            while bytes > capacity.content_bytes || entries > capacity.entries {
                let before = (page.size().stored, page.entries());
                let Some(subject) = page.leave_out_last(SubjectLimit::Website)
                else {
                    break;
                };
                removed.push(subject);
                bytes = bytes - before.0 + page.size().stored;
                entries = entries - before.1 + page.entries();
            }
            if page.subjects() < kept {
                removed.extend(
                    page.arrange(measures.page(&page.home.page), linked),
                );
            }
        }
        removed
            .into_iter()
            .enumerate()
            .filter(|(page, removed)| changed[*page] || !removed.is_empty())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{
            NamedNode,
            PAGE_SUBJECTS,
            PageMeasures,
            PublicationCapacity,
            RdfPage,
            RdfPageLimits,
            ShownSubject,
            SiteIssue,
            SubjectLimit,
        },
        crate::app::quick_build::{page_measure::Measure, rdf_page::PageHome},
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
        RdfPageLimits::fit(pages, measures, capacity, &HashSet::new())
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
        assert_eq!(limits.left(), 1);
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
