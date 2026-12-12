//! The image of a brand mark: an embedded `data:` image published once beside
//! the website, or a link to an image the website or another host serves.
use {
    super::super::{
        site_base::SiteBases,
        site_link::{HEADER_SCHEMES, SiteLink},
    },
    crate::publication::render::model::Plan,
    anyhow::{Result, bail, ensure},
    base64::{Engine, engine::general_purpose::STANDARD},
    oxrdf::{Literal, Term},
    sha2::{Digest, Sha256},
};

/// The largest embedded brand image, before base64 encoding.
const MAX_EMBEDDED_BYTES: usize = 256 * 1024;

#[derive(Clone)]
pub(super) enum MarkImage {
    /// A validated image the website publishes at its route.
    Embedded { route: String, bytes: Vec<u8> },
    /// An image the website or another host already serves.
    Linked(SiteLink),
}

impl MarkImage {
    /// Read an image value: a path that names a collected repository image,
    /// such as `docs/assets/logo.svg`, links to that image's published asset;
    /// anything else follows [`MarkImage::try_new`].
    pub async fn read(
        plan: &Plan,
        value: &str,
        bases: &SiteBases,
    ) -> Result<Self> {
        if !value.contains(':') {
            let mut rows = plan
                .source
                .subjects(
                    "sourcePath",
                    &Term::Literal(Literal::new_simple_literal(value)),
                    2,
                )
                .await?;
            while let Some(row) = rows.next().await? {
                if let Term::NamedNode(asset) = &row["subject"] &&
                    plan.source.has_type(asset, "BinaryAsset").await?
                {
                    let route = plan.source.text(asset, "route").await?;
                    return Self::try_new(&route, bases);
                }
            }
        }
        Self::try_new(value, bases)
    }

    pub fn try_new(value: &str, bases: &SiteBases) -> Result<Self> {
        let Some(data) = value.strip_prefix("data:") else {
            return Ok(Self::Linked(SiteLink::authored(
                value,
                HEADER_SCHEMES,
                "brand image",
                bases,
            )?));
        };
        let Some((media, payload)) = data.split_once(',') else {
            bail!("brand image data URL lacks a payload")
        };
        let (mime, extension) = match media {
            "image/svg+xml;base64" => ("image/svg+xml", "svg"),
            "image/png;base64" => ("image/png", "png"),
            _ => {
                bail!(
                    "brand image data URL must be base64 image/svg+xml or \
                     image/png"
                )
            },
        };
        ensure!(
            payload.len() <= MAX_EMBEDDED_BYTES.div_ceil(3) * 4,
            "brand image exceeds {MAX_EMBEDDED_BYTES} bytes"
        );
        let bytes = STANDARD.decode(payload)?;
        ensure!(
            bytes.len() <= MAX_EMBEDDED_BYTES,
            "brand image exceeds {MAX_EMBEDDED_BYTES} bytes"
        );
        crate::publication::image_assets::validate(&bytes, mime)?;
        let digest = hex::encode(Sha256::digest(&bytes));
        Ok(Self::Embedded {
            route: format!("brand/mark-{}.{extension}", &digest[..16]),
            bytes,
        })
    }

    /// The `src` from a page whose path to the website root is `prefix`.
    pub fn src(&self, prefix: &str) -> String {
        match self {
            Self::Embedded { route, .. } => format!("{prefix}{route}"),
            Self::Linked(link) => link.href(prefix),
        }
    }

    /// The published route and content of an embedded image.
    pub fn embedded(&self) -> Option<(&str, &[u8])> {
        match self {
            Self::Embedded { route, bytes } => Some((route, bytes)),
            Self::Linked(_) => None,
        }
    }

    /// The width-to-height ratio of an embedded SVG's `viewBox`, so a
    /// header can reserve exactly the space an edge-anchored mark overhangs.
    pub fn aspect(&self) -> Option<f32> {
        let (route, bytes) = self.embedded()?;
        if !route.ends_with(".svg") {
            return None;
        }
        let text = std::str::from_utf8(bytes).ok()?;
        let root = &text[text.find("<svg")?..];
        let root = &root[..root.find('>')?];
        let start = root.find("viewBox=\"")? + "viewBox=\"".len();
        let value = &root[start..];
        let value = &value[..value.find('"')?];
        let numbers: Vec<f32> = value
            .split(|c: char| c == ' ' || c == ',')
            .filter(|part| !part.is_empty())
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        match numbers.as_slice() {
            [_, _, width, height] if *width > 0.0 && *height > 0.0 => {
                Some(width / height)
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod aspect_tests {
    use super::MarkImage;

    #[test]
    fn an_embedded_svg_mark_reports_its_view_box_aspect() {
        let image = MarkImage::Embedded {
            route: "brand/mark-0.svg".to_owned(),
            bytes: br#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 325 44"></svg>"#.to_vec(),
        };
        let aspect = image.aspect().expect("aspect");
        assert!((aspect - 325.0 / 44.0).abs() < 1e-4);
        let png = MarkImage::Embedded {
            route: "brand/mark-0.png".to_owned(),
            bytes: Vec::new(),
        };
        assert_eq!(png.aspect(), None);
    }
}
