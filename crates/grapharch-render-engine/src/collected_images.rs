//! A bounded publication index and byte restoration for retained image assets.
use {
    super::model::{Plan, node},
    anyhow::{Result, ensure},
    grapharch_core::{dataset::Dataset, namespace::term},
    oxrdf::{NamedNode, Term},
    std::{collections::HashMap, path::Path},
};

#[derive(Default)]
pub struct Images {
    assets:     HashMap<NamedNode, Asset>,
    references: HashMap<(NamedNode, String), Reference>,
}
struct Asset {
    route: String,
    mime:  String,
}
struct Reference {
    url:   String,
    asset: Option<NamedNode>,
}

impl Images {
    pub async fn read(plan: &Plan) -> Result<Self> {
        let remote = grapharch_core::remote_image::RemoteImagePolicy::read(
            &plan.source,
            &plan.profile,
        )
        .await?;
        let mut images = Self::default();
        let mut routes = HashMap::<String, (NamedNode, String)>::new();
        let mut assets = plan.assets().await?;
        while let Some(row) = assets.next().await? {
            let id = node(&row["asset"])?;
            let mime = match plan.source.optional(id, "format").await? {
                Some(Term::Literal(mime)) => mime.value().to_owned(),
                None if plan.renderer ==
                    grapharch_core::definitions::Renderer::Website =>
                {
                    continue
                },
                _ => anyhow::bail!("{id} missing or invalid format literal"),
            };
            if !matches!(
                mime.as_str(),
                "image/svg+xml" | "image/png" | "image/jpeg"
            ) {
                ensure!(
                    plan.renderer ==
                        grapharch_core::definitions::Renderer::Website,
                    "unsupported collected image MIME {mime}"
                );
                // Website plans also retain downloadable non-image artifacts.
                continue;
            }
            ensure!(
                images.assets.len() <
                    grapharch_core::family_limits::AUTHORED_ASSETS,
                "publication exceeds image asset budget"
            );
            let route = plan.source.text(id, "route").await?;
            ensure!(
                route.len() <= 1024 &&
                    route.starts_with("assets/") &&
                    route.split('/').all(|part| {
                        !part.is_empty() &&
                            part.len() <= 255 &&
                            part != "." &&
                            part != ".." &&
                            part.chars().all(|c| {
                                c.is_ascii_alphanumeric() ||
                                    matches!(c, '.' | '-' | '_')
                            })
                    }),
                "invalid collected image asset route {route}"
            );
            let extension = match mime.as_str() {
                "image/svg+xml" => ".svg",
                "image/png" => ".png",
                _ => ".jpg",
            };
            ensure!(
                route.ends_with(extension) ||
                    (mime == "image/jpeg" && route.ends_with(".jpeg")),
                "image route extension disagrees with MIME"
            );
            // One file of the repository can be collected more than once, such
            // as for the logo and for the text that shows it.
            let digest = plan.source.text(id, "contentDigest").await?;
            if let Some((other, content)) =
                routes.insert(route.clone(), (id.clone(), digest.clone()))
            {
                ensure!(
                    content == digest,
                    "the images {other} and {id} differ, and both are \
                     published at {route}"
                );
            }
            images.assets.insert(id.clone(), Asset { route, mime });
        }
        let entries = Dataset::logical_pattern(
            &plan.handle.snapshot,
            &format!(
                "{} {} ?entry . ?entry {} ?fragment",
                plan.handle.id,
                term("entry"),
                term("fragment")
            ),
            200,
        );
        // Keep direct references separate from positive inheritance paths:
        // a zero-length path would enumerate unrelated graph nodes, including
        // large retained artifact literals, before joining selected entries.
        let owners = plan.source.pattern(
            &format!("?fragment {}+ ?owner", term("derivedFrom")),
            201,
        );
        let references = |owner: &str| {
            plan.source.pattern(
                &format!(
                    "{owner} {} ?reference . ?reference \
                     <http://purl.org/dc/terms/identifier> ?original ; {} ?url",
                    term("reference"),
                    term("url")
                ),
                202,
            )
        };
        let own = references("?fragment");
        let inherited = references("?owner");
        let asset = plan.source.pattern(
            &format!("?reference {} ?asset", term("asset")),
            203,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?fragment ?original ?url ?asset WHERE {{ {{ \
                 {entries} {own} OPTIONAL {{ {asset} }} }} UNION {{ {entries} \
                 {owners} {inherited} OPTIONAL {{ {asset} }} }} }}"
            ))
            .await?;
        let mut count = 0;
        let mut bytes = 0;
        while let Some(row) = rows.next().await? {
            let fragment = node(&row["fragment"])?;
            let (Term::Literal(original), Term::Literal(url)) =
                (&row["original"], &row["url"])
            else {
                anyhow::bail!(
                    "collected reference identifier and URL must be literals"
                )
            };
            let asset = row.get("asset").map(node).transpose()?.cloned();
            if plan.renderer == grapharch_core::definitions::Renderer::Website {
                let image = asset
                    .as_ref()
                    .is_some_and(|asset| images.assets.contains_key(asset));
                let badge = url::Url::parse(url.value())
                    .is_ok_and(|url| grapharch_core::reference::is_badge(&url));
                if !image && !badge {
                    // Other website references are resolved by the site
                    // catalog.
                    continue;
                }
            }
            count += 1;
            ensure!(
                count <= 16384,
                "publication reference index exceeds entry budget"
            );
            let original = original.value().to_owned();
            let url = url.value().to_owned();
            bytes += original.len() + url.len() + fragment.as_str().len();
            ensure!(
                bytes <= 8 * 1024 * 1024,
                "publication reference index exceeds byte budget"
            );
            let parsed = url::Url::parse(&url)?;
            let retained = asset.as_ref().is_some_and(|asset| {
                parsed.scheme() == "urn" && url == asset.as_str()
            });
            ensure!(
                matches!(parsed.scheme(), "https" | "http" | "mailto") ||
                    retained,
                "unsafe collected reference URL {url}"
            );
            // An image its collector could not publish has no bytes and a
            // quality issue: it is shown as its alternative text.
            if retained &&
                asset
                    .as_ref()
                    .is_some_and(|asset| !images.assets.contains_key(asset))
            {
                continue;
            }
            // A remote image of a host the allowlist does not allow was never
            // fetched and has no retained asset. An allowed image must have
            // its bytes, a PDF being complete offline, unless its collector
            // recorded it as unavailable with a quality issue: then it is
            // linked.
            let linked = match &asset {
                Some(asset)
                    if !images.assets.contains_key(asset) &&
                        matches!(parsed.scheme(), "https" | "http") =>
                {
                    !remote.allows(&parsed) ||
                        plan.source
                            .has_type(asset, "UnavailableRemoteImage")
                            .await?
                },
                _ => false,
            };
            let asset = asset.filter(|_| !linked);
            if let Some(asset) = &asset {
                ensure!(
                    matches!(parsed.scheme(), "https" | "http") || retained,
                    "unsafe collected image URL {url}"
                );
                ensure!(
                    images.assets.contains_key(asset),
                    "reference image is absent from the pinned publication \
                     assets"
                );
            }
            let key = (fragment.clone(), original);
            if let Some(previous) = images.references.get(&key) {
                ensure!(
                    previous.url == url && previous.asset == asset,
                    "ambiguous collected reference"
                );
            } else {
                images.references.insert(key, Reference { url, asset });
            }
        }
        Ok(images)
    }

    pub fn asset_route(&self, asset: &NamedNode) -> Result<&str> {
        self.assets
            .get(asset)
            .map(|asset| asset.route.as_str())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "product logo is absent from the pinned publication assets"
                )
            })
    }

    pub fn link(&self, fragment: &NamedNode, original: &str) -> Option<&str> {
        self.references
            .get(&(fragment.clone(), original.into()))
            .map(|reference| {
                match &reference.asset {
                    Some(asset) => {
                        self.assets
                            .get(asset)
                            .expect("indexed image asset")
                            .route
                            .as_str()
                    },
                    None => reference.url.as_str(),
                }
            })
    }

    /// The route of the retained image `fragment` shows as `original`;
    /// `None` when there is none, so its alternative text is shown.
    pub fn image(&self, fragment: &NamedNode, original: &str) -> Option<&str> {
        let asset = self
            .references
            .get(&(fragment.clone(), original.into()))?
            .asset
            .as_ref()?;
        Some(
            self.assets
                .get(asset)
                .expect("indexed image asset")
                .route
                .as_str(),
        )
    }

    pub async fn write(
        &self,
        plan: &Plan,
        stage: &Path,
    ) -> Result<Vec<String>> {
        let mut files = Vec::new();
        let mut total = 0usize;
        let mut assets: Vec<_> = self.assets.iter().collect();
        assets.sort_by(|a, b| a.1.route.cmp(&b.1.route));
        // Images at one address have the same content.
        assets.dedup_by(|a, b| a.1.route == b.1.route);
        for (id, asset) in assets {
            let bytes = super::image_data::read(plan, id, &asset.mime).await?;
            total += bytes.len();
            ensure!(
                total <=
                    grapharch_core::image_assets::MAX_PUBLICATION_IMAGE_BYTES,
                "publication images exceed total byte budget"
            );
            let path = stage.join(&asset.route);
            async_fs_io::ensure_dir(path.parent().expect("image asset parent"))
                .await?;
            async_fs_io::write_bytes(path, (bytes).as_ref()).await?;
            files.push(asset.route.clone());
        }
        Ok(files)
    }
}
