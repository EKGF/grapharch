//! Fits the pages of the RDF files in what the rest of the website leaves.
use {
    super::{page_measure::PageMeasures, rdf_page::RdfPage},
    grapharch_core::{
        publication_capacity::PublicationCapacity,
        subject_limit::SubjectLimit,
    },
    oxrdf::NamedNode,
    std::collections::HashSet,
};

/// What fitting the pages of one website changes.
pub(super) struct PageFit {
    /// The subjects that each page no longer shows.
    // bounded: one per page, with the page's subjects.
    removed: Vec<Vec<NamedNode>>,
    // bounded: one per page.
    changed: Vec<bool>,
}

impl PageFit {
    /// Divide the subjects of each page beside its other content.
    pub(super) fn arrange(
        pages: &mut [RdfPage],
        measures: &PageMeasures,
        linked: &HashSet<NamedNode>,
    ) -> Self {
        let (removed, changed) = pages
            .iter_mut()
            .map(|page| {
                let before = page.parts().clone();
                let removed =
                    page.arrange(measures.page(&page.home.page), linked);
                let changed =
                    page.parts().is_divided() || *page.parts() != before;
                (removed, changed)
            })
            .unzip();
        Self { removed, changed }
    }

    /// The Markdown of the whole website.
    pub(super) fn bytes(pages: &[RdfPage], measures: &PageMeasures) -> usize {
        measures.bytes +
            pages.iter().map(|page| page.size().stored).sum::<usize>()
    }

    /// Leave out what has no room, and return the index of each changed page
    /// with the subjects it no longer shows.
    pub(super) fn cut(
        self,
        pages: &mut [RdfPage],
        measures: &PageMeasures,
        capacity: PublicationCapacity,
        linked: &HashSet<NamedNode>,
    ) -> Vec<(usize, Vec<NamedNode>)> {
        let Self { mut removed, changed } = self;
        let mut bytes = Self::bytes(pages, measures);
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
