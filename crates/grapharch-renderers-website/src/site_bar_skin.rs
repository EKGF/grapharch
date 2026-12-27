//! Read the skin a website's specifications wear in their site bar: the
//! site's brand logo, its skin and its theme tokens scoped to the bar.
use {
    super::{site_base::SiteBases, site_chrome, theme::Theme},
    anyhow::Result,
    grapharch_render_engine::{
        model::Plan,
        site_bar_skin::{SiteBarLogo, SiteBarSkin},
    },
    std::future::Future,
};

/// Reads the skin a website's specifications wear in their site bar. A trait,
/// because the skin is the render engine's type while the Website suite owns
/// the theme and chrome it is read from.
pub trait WebsiteSiteBarSkin: Sized {
    /// The skin of the website `plan` publishes.
    fn read(plan: &Plan) -> impl Future<Output = Result<Self>> + Send;
}

impl WebsiteSiteBarSkin for SiteBarSkin {
    async fn read(plan: &Plan) -> Result<Self> {
        let (theme, _) = Theme::read(plan).await?;
        let tokens = site_chrome::ThemeTokens::read(plan)
            .await?
            .css(".site-bar")?;
        let sources = site_chrome::ChromeSources::read(plan).await?;
        let bases = SiteBases::read(plan).await?;
        let logo = site_chrome::SiteIdentity::read(plan, &sources, &bases)
            .await?
            .brand_image()
            .map(|(src, site_relative)| SiteBarLogo::new(src, site_relative));
        Ok(Self::new(theme.community(), logo, tokens))
    }
}
