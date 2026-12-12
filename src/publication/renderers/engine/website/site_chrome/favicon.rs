//! The website's browser icon: `ga:favicon` on the profile, an embedded
//! `data:` image or a link the website or another host serves.
use {
    super::{super::site_base::SiteBases, mark_image::MarkImage},
    crate::publication::renderers::engine::{
        markup::html_escape as esc,
        model::Plan,
    },
    anyhow::{Result, bail},
    oxrdf::Term,
    std::path::Path,
};

pub(in crate::publication::renderers::engine::website) struct Favicon(
    Option<MarkImage>,
);

impl Favicon {
    pub async fn read(plan: &Plan) -> Result<Self> {
        match plan.source.optional(&plan.profile, "favicon").await? {
            None => Ok(Self(None)),
            Some(Term::Literal(value)) => {
                let bases = SiteBases::read(plan).await?;
                Ok(Self(Some(
                    MarkImage::read(plan, value.value(), &bases).await?,
                )))
            },
            Some(_) => bail!("ga:favicon must be an image URL literal"),
        }
    }

    /// The `<link rel="icon">` of a page whose path to the root is `prefix`;
    /// an empty icon without a declaration, so browsers request none.
    pub fn html(&self, prefix: &str) -> String {
        match &self.0 {
            Some(image) => {
                format!(
                    "<link rel=\"icon\" href=\"{}\">",
                    esc(&image.src(prefix))
                )
            },
            None => "<link rel=\"icon\" href=\"data:,\">".into(),
        }
    }

    /// Publish an embedded icon once.
    pub async fn assets(
        &self,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        let Some((route, bytes)) =
            self.0.as_ref().and_then(MarkImage::embedded)
        else {
            return Ok(());
        };
        if !files.iter().any(|file| file == route) {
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
