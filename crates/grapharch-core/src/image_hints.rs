//! Typed image presentation hints retain ordinary author-provided titles.
use {
    anyhow::{Result, ensure},
    serde::{Deserialize, Serialize},
};
const PREFIX: &str = "grapharch:image ";
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorScheme {
    Light,
    Dark,
}
/// The screen sizes on which an image alternative is displayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Viewport {
    Wide,
    Narrow,
}
/// An authored width or height: a number with an optional `px`, `em`, `rem`
/// or `%` unit, as HTML attributes and Material attribute lists write it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CssLength(String);
impl CssLength {
    pub fn try_new(value: &str) -> Result<Self> {
        let number = value
            .strip_suffix("px")
            .or_else(|| value.strip_suffix("rem"))
            .or_else(|| value.strip_suffix("em"))
            .or_else(|| value.strip_suffix('%'))
            .unwrap_or(value);
        ensure!(
            !number.is_empty() &&
                number.len() <= 8 &&
                number.bytes().all(|b| b.is_ascii_digit() || b == b'.') &&
                number.parse::<f64>().is_ok_and(|n| n > 0.0),
            "image length must be a positive number with px, em, rem or %: \
             {value}"
        );
        Ok(Self(value.into()))
    }

    /// The length in pixels, unless it is relative to something.
    pub fn pixels(&self) -> Option<f64> {
        self.0.strip_suffix("px").unwrap_or(&self.0).parse().ok()
    }

    /// The CSS value; a bare number is in pixels.
    pub fn css(&self) -> String {
        if self.0.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            format!("{}px", self.0)
        } else {
            self.0.clone()
        }
    }
}
impl TryFrom<String> for CssLength {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self> { Self::try_new(&value) }
}
impl From<CssLength> for String {
    fn from(value: CssLength) -> Self { value.0 }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageHints {
    /// The authored display width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width:           Option<CssLength>,
    /// The authored display height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height:          Option<CssLength>,
    #[serde(default)]
    pub interactive_svg: bool,
    /// Put a standalone interactive SVG directly after the website page title.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub page_lead:       bool,
    #[serde(default)]
    pub color_scheme:    Option<ColorScheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport:        Option<Viewport>,
    /// A numbered figure captioned with the image's alternative text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub figure:          bool,
    #[serde(default)]
    pub title:           Option<String>,
}
impl ImageHints {
    pub fn parse(title: &str) -> Result<Self> {
        ensure!(
            title.len() <= 8192,
            "image title exceeds 8192 bytes"
        );
        if let Some(encoded) = title.strip_prefix(PREFIX) {
            return Ok(serde_json::from_str(encoded)?);
        }
        let Some(tokens) = title.strip_prefix("grapharch:") else {
            return Ok(Self {
                title: (!title.is_empty()).then(|| title.into()),
                ..Self::default()
            });
        };
        let mut hints = Self::default();
        for token in tokens.split(';') {
            match token {
                "interactive-svg" => {
                    ensure!(
                        !hints.interactive_svg,
                        "duplicate image interaction hint"
                    );
                    hints.interactive_svg = true;
                },
                "page-lead" => {
                    ensure!(!hints.page_lead, "duplicate page lead image hint");
                    hints.page_lead = true;
                },
                "figure" => {
                    ensure!(!hints.figure, "duplicate image figure hint");
                    hints.figure = true;
                },
                "wide" | "narrow" => {
                    ensure!(
                        hints.viewport.is_none(),
                        "conflicting image viewport hints"
                    );
                    hints.viewport = Some(
                        if token == "wide" {
                            Viewport::Wide
                        } else {
                            Viewport::Narrow
                        },
                    );
                },
                "only-light" | "only-dark" => {
                    ensure!(
                        hints.color_scheme.is_none(),
                        "conflicting image color scheme hints"
                    );
                    hints.color_scheme = Some(
                        if token == "only-light" {
                            ColorScheme::Light
                        } else {
                            ColorScheme::Dark
                        },
                    );
                },
                _ => {
                    anyhow::bail!(
                        "unsupported image presentation hint: {token}"
                    )
                },
            }
        }
        Ok(hints)
    }

    pub fn encoded(&self) -> Result<String> {
        let encoded = format!("{PREFIX}{}", serde_json::to_string(self)?);
        ensure!(
            encoded.len() <= 8192,
            "image hints exceed 8192 bytes"
        );
        Ok(encoded)
    }
}
#[cfg(test)]
mod tests {
    use super::{ColorScheme, ImageHints, Viewport};
    #[test]
    fn image_hints_keep_titles_and_compose_presentation_axes() {
        let mut hints = ImageHints::parse("Original copyright title").unwrap();
        hints.interactive_svg = true;
        hints.color_scheme = Some(ColorScheme::Dark);
        assert_eq!(
            ImageHints::parse(&hints.encoded().unwrap()).unwrap(),
            hints
        );
        let shorthand =
            ImageHints::parse("grapharch:interactive-svg;only-light").unwrap();
        assert!(shorthand.interactive_svg);
        assert_eq!(shorthand.color_scheme, Some(ColorScheme::Light));
        assert!(ImageHints::parse("grapharch:only-light;only-dark").is_err());
        let narrow = ImageHints::parse("grapharch:only-dark;narrow").unwrap();
        assert_eq!(narrow.color_scheme, Some(ColorScheme::Dark));
        assert_eq!(narrow.viewport, Some(Viewport::Narrow));
        assert_eq!(
            ImageHints::parse(&narrow.encoded().unwrap()).unwrap(),
            narrow
        );
        assert!(ImageHints::parse("grapharch:wide;narrow").is_err());
        let figure = ImageHints::parse("grapharch:figure;only-light").unwrap();
        assert!(figure.figure && figure.title.is_none());
        assert_eq!(
            ImageHints::parse(&figure.encoded().unwrap()).unwrap(),
            figure
        );
        assert!(ImageHints::parse("grapharch:figure;figure").is_err());
        assert!(ImageHints::parse("grapharch:onclick=alert(1)").is_err());
        assert!(
            ImageHints::parse("grapharch:image {\"unknown\":true}").is_err()
        );
        let sized = ImageHints {
            width: Some(super::CssLength::try_new("640").unwrap()),
            height: Some(super::CssLength::try_new("50%").unwrap()),
            ..ImageHints::default()
        };
        assert_eq!(
            ImageHints::parse(&sized.encoded().unwrap()).unwrap(),
            sized
        );
        assert_eq!(
            sized.width.as_ref().unwrap().pixels(),
            Some(640.0)
        );
        assert_eq!(sized.height.unwrap().pixels(), None);
        assert_eq!(sized.width.unwrap().css(), "640px");
        assert!(super::CssLength::try_new("1;x").is_err());
        assert!(
            ImageHints::parse("grapharch:image {\"width\":\"calc(1)\"}")
                .is_err()
        );
    }
}
