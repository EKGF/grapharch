//! Describe image requests in source fragments, then schedule distinct image
//! inputs after the Markdown batch has completed. No source file is reopened.
use {
    super::{BadgeImage, HttpImage, LocalImageFile},
    anyhow::{Result, ensure},
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        diagnostics::SourceLocation,
        namespace::term,
        quality_result::QualityResult,
        remote_image::{CacheMode, RemoteImageCache, RemoteImagePolicy},
        unresolved_image::UnresolvedImage,
        view::RevisionView,
    },
    oxrdf::{GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term},
    pulldown_cmark::{Event, Parser, Tag},
    std::{
        collections::{BTreeMap, BTreeSet, HashSet},
        path::Path,
        sync::Arc,
    },
};

/// An HTTPS image requested by collected Markdown in a project.
#[derive(Clone, Debug)]
pub struct HttpImageRequest {
    /// Source URL. Discovery never fetches it.
    pub url:   String,
    /// Stable project-scoped identity of the retained image.
    pub asset: NamedNode,
}

/// Embedders can supply specialized image collectors, including recorded
/// sources. The default publication pipeline uses the bounded HTTPS collector.
pub type AssetCollectorFactory<'a> = dyn Fn(&str, &HttpImageRequest) -> Result<Arc<dyn Collector>>
    + Send
    + Sync
    + 'a;

pub fn default_http_image_factory(
    project: &str,
    request: &HttpImageRequest,
) -> Result<Arc<dyn Collector>> {
    cached_http_image(project, request, CacheMode::Network)
}

/// The bounded HTTPS collector keeping images in the user's remote image
/// cache; `CacheMode::CacheOnly` never contacts the image host.
pub fn cached_http_image(
    project: &str,
    request: &HttpImageRequest,
    mode: CacheMode,
) -> Result<Arc<dyn Collector>> {
    Ok(Arc::new(
        HttpImage::new(project, &request.url)?
            .with_cache(RemoteImageCache::user()?, mode),
    ))
}

pub fn generated_binding<'a>(
    root: Option<&Path>,
    source: &Path,
    destination: &str,
    bindings: Option<&'a BTreeMap<String, NamedNode>>,
) -> Result<Option<&'a NamedNode>> {
    let (Some(root), Some(bindings)) = (root, bindings) else {
        return Ok(None);
    };
    let root_url = url::Url::from_directory_path(root)
        .map_err(|()| anyhow::anyhow!("invalid image root"))?;
    // File URLs remove Windows canonical verbatim prefixes. Compare both
    // paths in that same representation without materializing generated files.
    let root = root_url
        .to_file_path()
        .map_err(|()| anyhow::anyhow!("invalid image root path"))?;
    let base = if destination.starts_with('/') {
        root_url
    } else {
        url::Url::from_file_path(source)
            .map_err(|()| anyhow::anyhow!("invalid image source"))?
    };
    let resolved = base.join(destination.trim_start_matches('/'))?;
    ensure!(
        resolved.scheme() == "file" && resolved.query().is_none(),
        "generated image requires a local path without query"
    );
    let path = resolved
        .to_file_path()
        .map_err(|()| anyhow::anyhow!("invalid generated image path"))?;
    ensure!(
        path.starts_with(&root),
        "generated image escapes documentation root"
    );
    let relative = grapharch_core::page::source_path(&root, &path)?;
    Ok(bindings.get(&relative))
}

/// The authored source of one Markdown page, which its image issues locate.
pub struct AuthoredPage<'a> {
    /// The page's path beneath the documentation root.
    pub file:   String,
    /// Its text before any normalization, so that lines are the author's.
    pub source: &'a str,
}

impl AuthoredPage<'_> {
    /// The issue of the image `destination` that the page cannot show.
    fn issue(
        &self,
        input: &FileInput,
        destination: &str,
        reason: UnresolvedImage,
    ) -> Result<Vec<Quad>> {
        // An included image is on no line of this page.
        let line = self
            .source
            .lines()
            .position(|line| line.contains(destination))
            .and_then(|index| u32::try_from(index + 1).ok());
        let issue = reason
            .issue(destination)
            .at(SourceLocation { file: self.file.clone(), line });
        let about = input.fragment_id();
        let id = grapharch_core::dataset::identity("unresolved-image", &[
            about.as_str(),
            destination,
        ]);
        QualityResult::contributed(&about, id, &issue)
    }
}

/// The retained image a Markdown destination names.
struct ImageTarget {
    asset: NamedNode,
    url:   String,
    /// Statements that request the asset.
    // bounded: at most one.
    facts: Vec<Quad>,
}

impl ImageTarget {
    /// The image `destination` names, or why the page cannot show it: no
    /// reason for a remote address that its renderer reports.
    async fn resolve(
        input: &FileInput,
        root: Option<&Path>,
        destination: &str,
        bindings: Option<&BTreeMap<String, NamedNode>>,
    ) -> std::result::Result<Self, Option<UnresolvedImage>> {
        if destination.len() > 4096 {
            return Err(Some(UnresolvedImage::Address));
        }
        match url::Url::parse(destination) {
            Ok(url) => {
                match HttpImage::new(input.project.as_str(), destination) {
                    Ok(image) => {
                        Ok(Self {
                            asset: image.id(),
                            url:   destination.to_owned(),
                            facts: Vec::new(),
                        })
                    },
                    // The allowlist refuses it too, with its own issue.
                    Err(_) if matches!(url.scheme(), "http" | "https") => {
                        Err(None)
                    },
                    Err(_) => Err(Some(UnresolvedImage::Address)),
                }
            },
            Err(url::ParseError::RelativeUrlWithoutBase) => {
                match Self::local(input, root, destination, bindings).await {
                    Ok(target) => Ok(target),
                    Err(_) => {
                        Err(Some(
                            LocalImageFile::refusal(
                                root,
                                input.path(),
                                destination,
                            )
                            .await,
                        ))
                    },
                }
            },
            Err(_) => Err(Some(UnresolvedImage::Address)),
        }
    }

    /// An image of the documentation tree, or one a collector generates.
    async fn local(
        input: &FileInput,
        root: Option<&Path>,
        destination: &str,
        bindings: Option<&BTreeMap<String, NamedNode>>,
    ) -> Result<Self> {
        let retained = |asset: NamedNode, facts| {
            Self { url: asset.as_str().to_owned(), asset, facts }
        };
        if let Some(asset) =
            generated_binding(root, input.path(), destination, bindings)?
        {
            return Ok(retained(asset.clone(), Vec::new()));
        }
        if let Some(root) = root &&
            destination.ends_with(".typ")
        {
            let (root, path) = LocalImageFile::reference_path(
                Some(root),
                input.path(),
                destination,
            )
            .await?;
            let path = async_fs_io::canonicalize(path).await?;
            let relative = grapharch_core::page::source_path(&root, &path)?;
            let asset =
                grapharch_core::dataset::identity("local-image-asset", &[
                    input.project.as_str(),
                    &relative,
                ]);
            let request = input.quad(
                &asset,
                "typstImageRequest",
                Literal::new_simple_literal(relative),
            );
            return Ok(retained(asset, vec![request]));
        }
        let image = LocalImageFile::reference(
            input.project.as_str(),
            root,
            input.path(),
            destination,
        )
        .await?;
        Ok(retained(image.id(), Vec::new()))
    }
}

/// The references to the images of `body`. An image that cannot be
/// published gets a quality issue located in `authored` and no reference.
pub async fn describe(
    input: &FileInput,
    root: Option<&Path>,
    body: &str,
    bindings: Option<&BTreeMap<String, NamedNode>>,
    authored: &AuthoredPage<'_>,
) -> Result<Vec<Quad>> {
    // bounded: 128 images per source.
    let mut unresolved = HashSet::<NamedOrBlankNode>::new();
    let mut seen = BTreeSet::new();
    let mut metadata = Vec::new();
    let mut interactive = BTreeSet::new();
    let mut schemes = BTreeMap::new();
    for event in Parser::new_ext(body, grapharch_core::markdown::options()) {
        let Event::Start(Tag::Image { dest_url, title, .. }) = event else {
            continue
        };
        if grapharch_core::icon::Icon::parse_uri(&dest_url)?.is_some() {
            continue;
        }
        let first = seen.insert(dest_url.to_string());
        let hints = grapharch_core::image_hints::ImageHints::parse(&title)?;
        if hints.interactive_svg && interactive.insert(dest_url.to_string()) {
            let reference = grapharch_core::dataset::identity(
                "markdown-image-reference",
                &[input.fragment_id().as_str(), &dest_url],
            );
            metadata.push(input.quad(
                &reference,
                "imagePresentation",
                Literal::new_simple_literal("interactive-svg"),
            ));
        }
        if let Some(scheme) = hints.color_scheme {
            let previous = schemes.insert(dest_url.to_string(), scheme);
            ensure!(
                previous.is_none_or(|value| value == scheme),
                "one image URL has conflicting color-scheme hints"
            );
            if previous.is_none() {
                let reference = grapharch_core::dataset::identity(
                    "markdown-image-reference",
                    &[input.fragment_id().as_str(), &dest_url],
                );
                let value = match scheme {
                    grapharch_core::image_hints::ColorScheme::Light => "light",
                    grapharch_core::image_hints::ColorScheme::Dark => "dark",
                };
                metadata.push(input.quad(
                    &reference,
                    "imageColorScheme",
                    Literal::new_simple_literal(value),
                ));
            }
        }
        if !first {
            continue;
        }
        ensure!(
            seen.len() <= 128,
            "Markdown source exceeds image request budget"
        );
        if let Some(badge) = BadgeImage::parse(&dest_url) {
            // A badge is a live status image: linked, never fetched, so an
            // unreachable or unusual badge can never fail the build.
            metadata.extend(badge.reference(&input.fragment_id()));
            continue;
        }
        let reference =
            grapharch_core::dataset::identity("markdown-image-reference", &[
                input.fragment_id().as_str(),
                &dest_url,
            ]);
        let ImageTarget { asset, url, facts } = match ImageTarget::resolve(
            input, root, &dest_url, bindings,
        )
        .await
        {
            Ok(target) => target,
            Err(refused) => {
                // Without a reference, publications show its alternative
                // text.
                unresolved.insert(reference.into());
                if let Some(reason) = refused {
                    metadata.extend(authored.issue(input, &dest_url, reason)?);
                }
                continue;
            },
        };
        metadata.extend(facts);
        metadata.extend([
            input.quad(&input.fragment_id(), "asset", asset.clone()),
            input.quad(
                &input.fragment_id(),
                "reference",
                reference.clone(),
            ),
            input.quad(&reference, "type", term("ExternalReference")),
            input.quad(&reference, "asset", asset.clone()),
            input.quad(
                &reference,
                "url",
                Literal::new_simple_literal(&url),
            ),
            Quad::new(
                reference,
                NamedNode::new_unchecked("http://purl.org/dc/terms/identifier"),
                Literal::new_simple_literal(dest_url.as_ref()),
                GraphName::DefaultGraph,
            ),
        ]);
    }
    // The presentation hints of an image that is not shown.
    metadata.retain(|quad| !unresolved.contains(&quad.subject));
    Ok(metadata)
}

/// Discover one image collector per distinct URL after source collection.
/// Already retained HTTPS images are still observed by the selected factory;
/// discovery does not impose an implicit cache or refresh policy.
pub async fn http_image_collectors(
    dataset: &Dataset,
    project: &str,
) -> Result<Vec<Arc<dyn Collector>>> {
    http_image_collectors_in(dataset, project, CacheMode::Network).await
}

/// Image collectors that fetch, or with [`CacheMode::CacheOnly`] read only
/// the remote image cache, as an offline build does.
pub async fn http_image_collectors_in(
    dataset: &Dataset,
    project: &str,
    mode: CacheMode,
) -> Result<Vec<Arc<dyn Collector>>> {
    http_image_collectors_with_factory(dataset, project, &|project, request| {
        cached_http_image(project, request, mode)
    })
    .await
}

/// Discover bounded, deduplicated requests and bind specialized collectors.
/// This is a collection-stage interface; renderers never use the factory.
pub async fn http_image_collectors_with_factory(
    dataset: &Dataset,
    project: &str,
    factory: &AssetCollectorFactory<'_>,
) -> Result<Vec<Arc<dyn Collector>>> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project).await?,
    );
    let pattern = view.pattern(
        &format!(
            "?fragment a {} ; {} ?reference ; {} ?asset . ?reference {} \
             ?asset ; {} ?url",
            term("Fragment"),
            term("reference"),
            term("asset"),
            term("asset"),
            term("url")
        ),
        0,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?asset ?url WHERE {{ {pattern} }} ORDER BY ?url \
             ?asset"
        ))
        .await?;
    let policy = RemoteImagePolicy::for_project(&view, project).await?;
    let mut requests = BTreeMap::new();
    let mut count = 0;
    while let Some(row) = rows.next().await? {
        count += 1;
        ensure!(
            count <= 4096,
            "project image discovery exceeds reference budget"
        );
        let (Term::NamedNode(asset), Term::Literal(url)) =
            (&row["asset"], &row["url"])
        else {
            anyhow::bail!(
                "image requests require named assets and literal URLs"
            )
        };
        ensure!(
            url.value().len() <= 4096 && asset.as_str().len() <= 4096,
            "image request identity exceeds byte budget"
        );
        // A repository-local image has already been collected from its Git
        // blob. Its explicit asset IRI is not an HTTP request.
        if url.value().starts_with("urn:") && url.value() == asset.as_str() {
            continue;
        }
        ensure!(
            url.value().len() <= 4096,
            "image request URL exceeds byte budget"
        );
        if BadgeImage::parse(url.value()).is_some() ||
            !policy.allows_text(url.value())
        {
            // A badge, or not on the allowlist: never fetched. Every source
            // path's remote images are requested only here.
            continue;
        }
        let image = HttpImage::new(project, url.value())?;
        ensure!(
            image.id() == *asset,
            "image request identity disagrees with its source URL"
        );
        requests.insert(url.value().to_owned(), asset.clone());
        ensure!(
            requests.len() <= 256,
            "project exceeds HTTP image request budget"
        );
    }
    let mut work = Vec::new();
    let mut identities = BTreeSet::new();
    for (url, asset) in requests {
        let collector = factory(project, &HttpImageRequest { url, asset })?;
        let identity = collector.identity()?;
        ensure!(
            identity.project == project,
            "image factory returned a collector for another project"
        );
        ensure!(
            identities.insert((
                identity.processor.to_owned(),
                identity.source.to_owned()
            )),
            "image factory returned colliding collector inputs"
        );
        work.push(collector);
    }
    Ok(work)
}

#[cfg(test)]
mod binding_tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn canonical_windows_roots_match_file_url_paths_without_materialized_assets()
     {
        let root = Path::new(r"\\?\C:\grapharch\docs");
        let source = root.join("concept/index.md");
        let asset = NamedNode::new("urn:diagram:asset").unwrap();
        let bindings =
            BTreeMap::from([("diagrams/example.svg".into(), asset.clone())]);
        for destination in ["../diagrams/example.svg", "/diagrams/example.svg"]
        {
            assert_eq!(
                generated_binding(
                    Some(root),
                    &source,
                    destination,
                    Some(&bindings)
                )
                .unwrap(),
                Some(&asset)
            );
        }
        assert!(
            generated_binding(
                Some(root),
                &source,
                "../../outside.svg",
                Some(&bindings)
            )
            .is_err()
        );
        assert!(
            generated_binding(
                Some(root),
                &source,
                "/../docs-sibling/outside.svg",
                Some(&bindings)
            )
            .is_err()
        );
    }

    #[test]
    fn generated_outputs_resolve_without_files_and_never_escape_the_root() {
        let root =
            std::env::temp_dir().join("grapharch-unmaterialized-image-root");
        let source = root.join("concept/index.md");
        let asset = NamedNode::new("urn:diagram:asset").unwrap();
        let bindings = BTreeMap::from([(
            "diagrams/out/example.svg".into(),
            asset.clone(),
        )]);
        for path in [
            "../diagrams/out/example.svg#darkable",
            "/diagrams/out/example.svg#darkable",
        ] {
            assert_eq!(
                generated_binding(Some(&root), &source, path, Some(&bindings))
                    .unwrap(),
                Some(&asset)
            );
        }
        assert!(
            generated_binding(
                Some(&root),
                &source,
                "../../outside.svg",
                Some(&bindings)
            )
            .is_err()
        );
        assert!(
            generated_binding(
                Some(&root),
                &source,
                "../missing.svg",
                Some(&bindings)
            )
            .unwrap()
            .is_none()
        );
    }
}
