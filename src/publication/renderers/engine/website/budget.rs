//! Artifact inventory bounds derived from the independent semantic producers.
use anyhow::{Result, ensure};
pub(super) const PAGES: usize = 256 + crate::publication::core::CODE_MAX_PAGES;
pub(super) const ASSETS: usize =
    crate::publication::core::family_limits::WEBSITE_ASSETS;
pub(super) const PROJECTIONS: usize = 256;
pub(super) const ALIASES: usize = 2048;
// Three base files; four bundled font and licence files with the embedded
// brand mark and favicon; two crawler indexes; three reports (quality,
// provenance, diagrams) and one quality report per declared chapter; one
// publication inventory; two search files; at most sixteen retained showcase
// introduction pages; the repository overview with one page per topic; and
// the sidebar interaction script.
const SHELL: usize = 3 +
    (4 + 2) +
    2 +
    (3 + crate::publication::core::chapter::MAX_CHAPTERS) +
    1 +
    2 +
    16 +
    REPOSITORY_PAGES +
    1;
const REPOSITORY_PAGES: usize =
    1 + crate::publication::core::repository::topic::Topic::ALL.len();
pub(in crate::publication::renderers) const MAX_ARTIFACTS: usize =
    // The common publisher adds its icon license and the companion PDF.
    PAGES +
        ASSETS +
        PROJECTIONS +
        ALIASES +
        SHELL +
        PAGES +
        REPOSITORY_PAGES +
        2;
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
        total: usize,
    ) -> Result<()> {
        ensure!(
            cards <= self.pages + REPOSITORY_PAGES,
            "website exceeds its social card budget"
        );
        ensure!(
            aliases <= ALIASES,
            "website exceeds {ALIASES} route aliases"
        );
        let semantic = self.selected + aliases + cards;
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
            210 + 193 + 193 + SHELL,
        )?;
        ArtifactBudget::new(PAGES, ASSETS, PROJECTIONS)?.validate(
            ALIASES,
            PAGES + REPOSITORY_PAGES,
            PAGES +
                ASSETS +
                PROJECTIONS +
                ALIASES +
                SHELL +
                PAGES +
                REPOSITORY_PAGES,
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
        // the repository overview with its four topics, and the sidebar
        // script.
        let shell = 3 + 6 + 2 + 4 + 1 + 2 + 16 + 5 + 1;
        ArtifactBudget::new(0, 0, 0)?.validate(0, 0, shell)?;
        // Every declared chapter may have a quality report of its own.
        ArtifactBudget::new(0, 0, 0)?.validate(0, 0, SHELL)
    }
    #[test]
    fn every_producer_keeps_its_existing_hard_bound() {
        assert!(ArtifactBudget::new(PAGES + 1, 0, 0).is_err());
        assert!(ArtifactBudget::new(0, ASSETS + 1, 0).is_err());
        assert!(ArtifactBudget::new(0, 0, PROJECTIONS + 1).is_err());
        let budget = ArtifactBudget::new(1, 1, 1).unwrap();
        assert!(budget.validate(ALIASES + 1, 0, ALIASES + 4).is_err());
        assert!(budget.validate(0, 0, 3 + SHELL + 1).is_err());
        assert!(budget.validate(0, 0, 2).is_err());
    }
}
