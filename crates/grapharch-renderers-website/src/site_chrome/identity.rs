//! The organization identity of a website header: a leading brand logo
//! (`ga:brandLogo`) and further identity marks (`ga:identityMark`) at its end.
//! The profile declares them, or else the nearest theme of its lineage, so a
//! house theme carries its organization's identity to every site using it.
//! An empty list, `ga:identityMark ()`, declares that there are no marks.
use {
    super::{brand_mark::BrandMark, chrome_sources::ChromeSources},
    crate::site_base::SiteBases,
    anyhow::{Result, ensure},
    grapharch_render_engine::model::Plan,
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

const MAX_MARKS: usize = 4;
pub(super) const NIL: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil";

pub(crate) struct SiteIdentity {
    brand: Option<BrandMark>,
    // bounded: at most MAX_MARKS identity marks.
    marks: Vec<BrandMark>,
}

impl SiteIdentity {
    pub async fn read(
        plan: &Plan,
        sources: &ChromeSources,
        bases: &SiteBases,
    ) -> Result<Self> {
        let brand = match sources.nearest(plan, "brandLogo").await? {
            None => None,
            Some(subject) => Some(Self::brand(plan, subject, bases).await?),
        };
        let marks = match sources.nearest(plan, "identityMark").await? {
            None => Vec::new(),
            Some(subject) => Self::marks(plan, subject, bases).await?,
        };
        Ok(Self { brand, marks })
    }

    /// The identity a single subject, such as a `ga:Umbrella`, declares
    /// itself: its required brand logo, with the identity marks that
    /// `marks_of` declares.
    pub async fn of(
        plan: &Plan,
        subject: &NamedNode,
        marks_of: &NamedNode,
        bases: &SiteBases,
    ) -> Result<Option<Self>> {
        if plan.source.optional(subject, "brandLogo").await?.is_none() {
            return Ok(None);
        }
        Ok(Some(Self {
            brand: Some(Self::brand(plan, subject, bases).await?),
            marks: Self::marks(plan, marks_of, bases).await?,
        }))
    }

    async fn brand(
        plan: &Plan,
        subject: &NamedNode,
        bases: &SiteBases,
    ) -> Result<BrandMark> {
        let mut rows = plan.source.objects(subject, "brandLogo").await?;
        let row = rows.next().await?.expect("declared brand logo");
        ensure!(
            rows.next().await?.is_none(),
            "{subject} declares more than one ga:brandLogo"
        );
        BrandMark::read(plan, &row["value"], bases).await
    }

    async fn marks(
        plan: &Plan,
        subject: &NamedNode,
        bases: &SiteBases,
    ) -> Result<Vec<BrandMark>> {
        // bounded: at most MAX_MARKS identity marks.
        let mut marks = Vec::new();
        let mut rows = plan.source.objects(subject, "identityMark").await?;
        while let Some(row) = rows.next().await? {
            if matches!(&row["value"], Term::NamedNode(list) if list.as_str() == NIL)
            {
                continue;
            }
            ensure!(
                marks.len() < MAX_MARKS,
                "{subject} declares more than {MAX_MARKS} identity marks"
            );
            marks.push(BrandMark::read(plan, &row["value"], bases).await?);
        }
        marks.sort_by_key(BrandMark::order);
        ensure!(
            marks
                .windows(2)
                .all(|pair| pair[0].order() != pair[1].order()),
            "identity marks require distinct orders"
        );
        Ok(marks)
    }

    /// Whether the header carries any organization identity.
    pub fn is_empty(&self) -> bool {
        self.brand.is_none() && self.marks.is_empty()
    }

    /// Whether the header names the organization of the website.
    pub fn has_brand(&self) -> bool { self.brand.is_some() }

    /// The organization the header navigation belongs to, for its label.
    pub fn organization(&self) -> Option<&str> {
        self.brand.as_ref().map(BrandMark::title)
    }

    /// The brand logo's `src` from the website root, and whether it is
    /// relative to that root.
    pub fn brand_image(&self) -> Option<(String, bool)> {
        self.brand.as_ref().map(|brand| {
            let src = brand.image().src("");
            let site_relative = src != brand.image().src("../");
            (src, site_relative)
        })
    }

    pub fn brand_html(&self, prefix: &str) -> String {
        self.brand
            .as_ref()
            .map(|brand| brand.brand_html(prefix))
            .unwrap_or_default()
    }

    pub fn marks_html(&self, prefix: &str) -> String {
        self.marks
            .iter()
            .map(|mark| mark.mark_html(prefix))
            .collect()
    }

    /// Publish every embedded image once.
    pub async fn assets(
        &self,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        for mark in self.brand.iter().chain(&self.marks) {
            let Some((route, bytes)) = mark.image().embedded() else {
                continue;
            };
            if files.iter().any(|file| file == route) {
                continue;
            }
            let path = stage.join(route);
            if let Some(parent) = path.parent() {
                async_fs_io::ensure_dir(parent).await?;
            }
            async_fs_io::write_bytes(path, bytes).await?;
            files.push(route.to_owned());
        }
        Ok(())
    }
}
