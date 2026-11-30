//! A hero's background image and icon, as Material's theme card banner shows
//! them: the image behind the title, the icon before it.
use super::super::markup::html_escape as esc;

pub(super) struct HeroMedia<'a> {
    /// The decided href of the background image, when it is loaded.
    pub background: Option<&'a str>,
    /// The bundled icon shortcode.
    pub icon:       Option<&'a str>,
}

const HERO: &str = "<div class=\"project-hero project-hero-introduction\">";
const CONTAINER: &str = "<div class=\"project-container\">";

impl HeroMedia<'_> {
    /// `body`, whose hero gains the background and icon.
    pub(super) fn apply(&self, body: &str) -> anyhow::Result<String> {
        let Some(start) = body.find(HERO) else {
            return Ok(body.to_owned());
        };
        let background = self
            .background
            .map(|href| {
                format!(
                    " data-hero-image \
                     style=\"background-image:url(&quot;{}&quot;)\"",
                    esc(href)
                )
            })
            .unwrap_or_default();
        let icon = match self.icon {
            Some(shortcode) => {
                match crate::publication::icon::Icon::from_source(
                    crate::publication::icon::IconShortcode::try_new(
                        shortcode,
                    )?,
                    Default::default(),
                )? {
                    Some(icon) => {
                        format!(
                            "<span class=\"project-hero-icon\">{}</span>",
                            icon.html()?
                        )
                    },
                    None => String::new(),
                }
            },
            None => String::new(),
        };
        let mut html =
            String::with_capacity(body.len() + background.len() + icon.len());
        html.push_str(&body[..start]);
        html.push_str(&HERO[..HERO.len() - 1]);
        html.push_str(&background);
        html.push('>');
        let rest = &body[start + HERO.len()..];
        match rest.strip_prefix(CONTAINER) {
            Some(after) => {
                html.push_str(&icon);
                html.push_str(CONTAINER);
                html.push_str(after);
            },
            None => html.push_str(rest),
        }
        Ok(html)
    }
}
