//! Artifact inventory bounds derived from the independent semantic producers.
use anyhow::{Result, ensure};
pub(super) use grapharch_render_engine::artifact_budget::{
    ALIASES,
    ASSETS,
    ONTOLOGY_DOWNLOAD_PAGES,
    ONTOLOGY_DOWNLOADS_PER_PAGE,
    PAGE_PARTS,
    PAGES,
    PROJECTIONS,
    REPOSITORY_PAGES,
    SEARCH_TEXTS,
    SHELL,
};
// An ontology page's downloads, its original and one file per format,
// always fit its allowance.
const _: () = assert!(
    grapharch_renderers_ontology_formats::DownloadFormat::ALL.len() <
        ONTOLOGY_DOWNLOADS_PER_PAGE
);
pub(super) struct ArtifactBudget {
    selected: usize,
    pages:    usize,
}
impl ArtifactBudget {
    pub fn new(
        pages: usize,
        assets: usize,
        projections: usize,
    ) -> Result<Self> {
        ensure!(
            pages <= PAGES,
            "website exceeds {PAGES}-page budget"
        );
        ensure!(
            assets <= ASSETS,
            "website exceeds {ASSETS}-asset budget"
        );
        ensure!(
            projections <= PROJECTIONS,
            "website exceeds {PROJECTIONS}-projection budget"
        );
        Ok(Self { selected: pages + assets + projections, pages })
    }

    pub fn validate(
        &self,
        aliases: usize,
        cards: usize,
        parts: usize,
        downloads: usize,
        total: usize,
    ) -> Result<()> {
        ensure!(
            downloads <=
                self.pages.min(ONTOLOGY_DOWNLOAD_PAGES) *
                    ONTOLOGY_DOWNLOADS_PER_PAGE,
            "website exceeds its ontology download budget"
        );
        ensure!(
            cards <= self.pages + REPOSITORY_PAGES,
            "website exceeds its social card budget"
        );
        ensure!(
            parts <= PAGE_PARTS + SEARCH_TEXTS,
            "website exceeds its budget of shared page parts and search texts"
        );
        ensure!(
            aliases <= ALIASES,
            "website exceeds {ALIASES} route aliases"
        );
        let semantic = self.selected + aliases + cards + parts + downloads;
        let shell = total.checked_sub(semantic).ok_or_else(|| {
            anyhow::anyhow!("website artifact inventory omits selected content")
        })?;
        ensure!(
            shell <= SHELL,
            "website exceeds {SHELL} generated shell artifacts"
        );
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retained_and_projected_representations_have_distinct_allowances()
    -> Result<()> {
        // The real Catalog has 210 authored pages and 193 interactive diagrams.
        ArtifactBudget::new(210, 193, 193)?.validate(
            0,
            0,
            0,
            0,
            210 + 193 + 193 + SHELL,
        )?;
        ArtifactBudget::new(PAGES, ASSETS, PROJECTIONS)?.validate(
            ALIASES,
            PAGES + REPOSITORY_PAGES,
            PAGE_PARTS + SEARCH_TEXTS,
            ONTOLOGY_DOWNLOAD_PAGES * ONTOLOGY_DOWNLOADS_PER_PAGE,
            ONTOLOGY_DOWNLOAD_PAGES * ONTOLOGY_DOWNLOADS_PER_PAGE +
                PAGES +
                ASSETS +
                PROJECTIONS +
                ALIASES +
                SHELL +
                PAGES +
                REPOSITORY_PAGES +
                PAGE_PARTS +
                SEARCH_TEXTS,
        )?;
        Ok(())
    }
    #[test]
    fn chapter_reports_both_brand_images_and_every_repository_page_fit()
    -> Result<()> {
        // GraphArch's own documentation: three base files, four bundled
        // font and licence files with an embedded mark and favicon, two
        // crawler indexes, three reports and one per-chapter quality report,
        // the inventory, two search files, sixteen showcase introductions,
        // the repository overview with its four topics, and the page and
        // sidebar scripts.
        let shell = 3 + 6 + 2 + 4 + 1 + 2 + 16 + 5 + 2;
        ArtifactBudget::new(0, 0, 0)?.validate(0, 0, 0, 0, shell)?;
        // Every declared chapter may have a quality report of its own.
        ArtifactBudget::new(0, 0, 0)?.validate(0, 0, 0, 0, SHELL)
    }
    #[test]
    fn every_producer_keeps_its_existing_hard_bound() {
        assert!(ArtifactBudget::new(PAGES + 1, 0, 0).is_err());
        assert!(ArtifactBudget::new(0, ASSETS + 1, 0).is_err());
        assert!(ArtifactBudget::new(0, 0, PROJECTIONS + 1).is_err());
        let budget = ArtifactBudget::new(1, 1, 1).unwrap();
        assert!(budget.validate(ALIASES + 1, 0, 0, 0, ALIASES + 4).is_err());
        assert!(budget.validate(0, 0, 0, 0, 3 + SHELL + 1).is_err());
        assert!(budget.validate(0, 0, 0, 0, 2).is_err());
        let downloads = ONTOLOGY_DOWNLOADS_PER_PAGE + 1;
        assert!(budget.validate(0, 0, 0, downloads, 3 + downloads).is_err());
        let parts = PAGE_PARTS + SEARCH_TEXTS + 1;
        assert!(budget.validate(0, 0, parts, 0, 3 + parts).is_err());
    }
}
