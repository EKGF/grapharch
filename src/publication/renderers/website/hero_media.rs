//! A hero's background image and icon, as Material's theme card banner shows
//! them: the image behind the title, the icon before it.
use crate::publication::renderers::engine::markup::html_escape as esc;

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
                match crate::publication::core::icon::Icon::from_source(
                    crate::publication::core::icon::IconShortcode::try_new(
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
        if !icon.is_empty() &&
            let Some(heading) = rest.strip_prefix(CONTAINER) &&
            heading.starts_with("<h1") &&
            let Some((opening, text)) = heading.split_once('>')
        {
            html.push_str(CONTAINER);
            html.push_str(opening);
            html.push('>');
            html.push_str(&icon);
            html.push_str(text);
        } else {
            html.push_str(rest);
        }
        Ok(html)
    }
}

#[cfg(test)]
mod tests {
    use super::{CONTAINER, HERO, HeroMedia};

    #[test]
    fn introduction_icon_stays_with_the_title() -> anyhow::Result<()> {
        let body = format!(
            "{HERO}{CONTAINER}<h1 id=\"guide\">Guide</h1><p>Some \
             context.</p></div></div>"
        );
        let decorated =
            HeroMedia { background: None, icon: Some("material-eye") }
                .apply(&body)?;
        assert!(
            decorated.contains(
                "<h1 id=\"guide\"><span class=\"project-hero-icon\">"
            )
        );
        assert!(decorated.contains("</span>Guide</h1><p>Some context.</p>"));
        assert_eq!(
            HeroMedia { background: None, icon: None }.apply(&body)?,
            body
        );
        Ok(())
    }
}
