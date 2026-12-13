//! Read the skin a website's specifications wear in their site bar: the
//! site's brand logo, its skin and its theme tokens scoped to the bar.
use {
    super::{site_chrome, theme::Theme},
    crate::publication::renderers::engine::{
        model::Plan,
        site_bar_skin::{SiteBarLogo, SiteBarSkin},
    },
    anyhow::Result,
};

impl SiteBarSkin {
    /// The skin of the website `plan` publishes.
    pub(in crate::publication::renderers) async fn read(
        plan: &Plan,
    ) -> Result<Self> {
        let (theme, _) = Theme::read(plan).await?;
        let tokens = site_chrome::ThemeTokens::read(plan)
            .await?
            .css(".site-bar")?;
        let sources = site_chrome::ChromeSources::read(plan).await?;
        let logo = site_chrome::SiteIdentity::read(plan, &sources)
            .await?
            .brand_image()
            .map(|(src, site_relative)| SiteBarLogo::new(src, site_relative));
        Ok(Self::new(theme.community(), logo, tokens))
    }
}
