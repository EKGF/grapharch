//! Material image URL fragments become typed presentation hints: `#only-light`
//! and `#only-dark` select a colour scheme, and `#darkable` pairs an SVG with
//! its `_dark` sibling (as `build_plantuml` names it) for dark mode.
use {
    super::LocalImageFile,
    crate::publication::{
        collectors::support::source::FileInput,
        core::image_hints::{ColorScheme, ImageHints},
    },
    anyhow::{Result, ensure},
    oxrdf::{Literal, NamedNode, Quad},
    pulldown_cmark::{Event, Parser, Tag},
    std::{collections::BTreeMap, path::Path},
};

/// A presentation fragment GraphArch reads from an image URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageFragment {
    OnlyLight,
    OnlyDark,
    Darkable,
}
impl ImageFragment {
    fn split(url: &str) -> Option<(&str, Self)> {
        let (path, fragment) = url.rsplit_once('#')?;
        let fragment = match fragment {
            "only-light" => Self::OnlyLight,
            "only-dark" => Self::OnlyDark,
            "darkable" => Self::Darkable,
            _ => return None,
        };
        Some((path, fragment))
    }
}

/// The light and `_dark` names of a darkable SVG.
struct DarkablePair {
    light: String,
    dark:  String,
}
impl DarkablePair {
    fn of(path: &str) -> Option<Self> {
        let stem = path.strip_suffix(".svg")?;
        let stem = stem.strip_suffix("_dark").unwrap_or(stem);
        Some(Self {
            light: format!("{stem}.svg"),
            dark:  format!("{stem}_dark.svg"),
        })
    }
}

/// Where a darkable image's `_dark` sibling may exist: a generated asset
/// predeclared by a collector, or a file in the documentation tree.
pub(in crate::publication::collectors) struct VariantProbe<'a> {
    pub(in crate::publication::collectors) project:  &'a str,
    pub(in crate::publication::collectors) root:     Option<&'a Path>,
    pub(in crate::publication::collectors) source:   &'a Path,
    pub(in crate::publication::collectors) bindings:
        Option<&'a BTreeMap<String, NamedNode>>,
}
impl VariantProbe<'_> {
    async fn exists(&self, url: &str) -> Result<bool> {
        // A remote image's sibling is never probed: that would be a fetch
        // outside the remote-image allowlist and its cache.
        if !matches!(
            url::Url::parse(url),
            Err(url::ParseError::RelativeUrlWithoutBase)
        ) {
            return Ok(false);
        }
        if super::markdown_images::generated_binding(
            self.root,
            self.source,
            url,
            self.bindings,
        )?
        .is_some()
        {
            return Ok(true);
        }
        Ok(
            LocalImageFile::reference(
                self.project,
                self.root,
                self.source,
                url,
            )
            .await
            .is_ok(),
        )
    }
}

/// A darkable image whose `_dark` sibling does not exist.
pub(in crate::publication::collectors) struct MissingDarkVariant(String);
impl MissingDarkVariant {
    const CODE: &'static str = "image-dark-variant-missing";

    pub(in crate::publication::collectors) fn message(&self) -> String {
        format!(
            "darkable image {} has no _dark variant; it is shown in both \
             schemes",
            self.0
        )
    }

    pub(in crate::publication::collectors) fn quads(
        &self,
        input: &FileInput,
        about: &NamedNode,
    ) -> Vec<Quad> {
        let message = self.message();
        let diagnostic = crate::publication::core::dataset::identity(
            "image-fragment-diagnostic",
            &[about.as_str(), &message],
        );
        vec![
            input.quad(about, "diagnostic", diagnostic.clone()),
            input.quad(
                &diagnostic,
                "type",
                crate::publication::core::namespace::term("Diagnostic"),
            ),
            input.quad(
                &diagnostic,
                "severity",
                Literal::new_simple_literal("warning"),
            ),
            input.quad(
                &diagnostic,
                "code",
                Literal::new_simple_literal(Self::CODE),
            ),
            input.quad(
                &diagnostic,
                "message",
                Literal::new_simple_literal(&message),
            ),
            input.quad(&diagnostic, "about", about.clone()),
        ]
    }
}

/// A body with its image fragments replaced, and the pairs it could not make.
pub(in crate::publication::collectors) struct Normalized {
    pub(in crate::publication::collectors) body:     String,
    pub(in crate::publication::collectors) warnings: Vec<MissingDarkVariant>,
}

pub(in crate::publication::collectors) async fn normalize(
    body: &str,
    probe: &VariantProbe<'_>,
) -> Result<Normalized> {
    ensure!(
        body.len() <= 1024 * 1024,
        "image fragment source exceeds 1 MiB"
    );
    let mut found = Vec::new(); // bounded: 128 images per source.
    for (event, range) in Parser::new_ext(
        body,
        crate::publication::core::markdown::options(),
    )
    .into_offset_iter()
    {
        let Event::Start(Tag::Image { dest_url, title, .. }) = event else {
            continue
        };
        let Some((path, fragment)) = ImageFragment::split(&dest_url) else {
            continue
        };
        ensure!(
            found.len() < 128,
            "image fragments exceed 128 per source"
        );
        ensure!(
            !path.contains(['<', '>', '\n', '\r']),
            "image fragment destination must be a bounded Markdown URL"
        );
        found.push((
            range,
            path.to_owned(),
            fragment,
            ImageHints::parse(&title)?,
        ));
    }
    let mut output = String::new();
    let mut warnings = Vec::new();
    let mut offset = 0;
    for (range, path, fragment, hints) in found {
        let raw = &body[range.clone()];
        let alt = &raw[..super::image_source::alt_end(raw)?];
        let with = |scheme: ColorScheme| -> Result<String> {
            ensure!(
                hints.color_scheme.is_none_or(|value| value == scheme),
                "conflicting authored image color schemes"
            );
            ImageHints { color_scheme: Some(scheme), ..hints.clone() }.encoded()
        };
        let rewritten = match fragment {
            ImageFragment::OnlyLight => {
                super::image_source::image(
                    alt,
                    &path,
                    &with(ColorScheme::Light)?,
                )
            },
            ImageFragment::OnlyDark => {
                super::image_source::image(
                    alt,
                    &path,
                    &with(ColorScheme::Dark)?,
                )
            },
            ImageFragment::Darkable => {
                match DarkablePair::of(&path) {
                    Some(pair) if probe.exists(&pair.dark).await? => {
                        format!(
                            "{}{}",
                            super::image_source::image(
                                alt,
                                &pair.light,
                                &with(ColorScheme::Light)?
                            ),
                            super::image_source::image(
                                alt,
                                &pair.dark,
                                &with(ColorScheme::Dark)?
                            )
                        )
                    },
                    _ => {
                        warnings.push(MissingDarkVariant(path.clone()));
                        super::image_source::image(
                            alt,
                            &path,
                            &hints.encoded()?,
                        )
                    },
                }
            },
        };
        output.push_str(&body[offset..range.start]);
        output.push_str(&rewritten);
        offset = range.end;
    }
    output.push_str(&body[offset..]);
    Ok(Normalized { body: output, warnings })
}

#[cfg(test)]
mod tests {
    use super::{VariantProbe, normalize};

    /// A remote darkable image is never probed for a sibling: that would be
    /// a fetch outside the remote-image allowlist.
    #[tokio::test]
    async fn remote_darkable_images_stay_single_with_a_warning() {
        let probe = VariantProbe {
            project:  "urn:p",
            root:     None,
            source:   std::path::Path::new("/nonexistent/index.md"),
            bindings: None,
        };
        let output =
            normalize("![R](https://example.org/a.svg#darkable)", &probe)
                .await
                .unwrap();
        assert!(output.body.contains("<https://example.org/a.svg>"));
        assert!(!output.body.contains("a_dark.svg"));
        assert_eq!(output.warnings.len(), 1);
    }
}
