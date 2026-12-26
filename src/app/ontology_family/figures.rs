//! Authored figures of a family chapter, and the images they show.
//!
//! A definition attaches ordered `ga:Figure` resources to an ontology with
//! `ga:figure`. Each names a retained image (`ga:asset`) and its caption
//! (`dct:title`). The chapter receives one fragment of numbered figures after
//! its introduction; renderers number and caption them.
use {
    super::{
        definitions::{ImageBase, ImageRoot},
        identity,
        q,
    },
    anyhow::{Result, bail, ensure},
    grapharch_collectors_image::LocalImageFile,
    grapharch_core::{
        Collector,
        diagnostics::Diagnostic,
        namespace::term,
        unresolved_image::UnresolvedImage,
        validation::unsigned,
        view::RevisionView,
    },
    oxrdf::{Literal, NamedNode, Quad, Term},
    std::{
        collections::BTreeMap,
        path::{Component, PathBuf},
        sync::Arc,
    },
};

const TITLE: &str = "http://purl.org/dc/terms/title";
const IDENTIFIER: &str = "http://purl.org/dc/terms/identifier";
const IMAGE_COLLECTOR: &str =
    "https://ekgf.org/ontology/grapharch#ImageCollector";
/// bounded: authored figures of one ontology chapter.
const MAX_FIGURES: usize = 64;
/// bounded: image collector uses of one definitions file.
const MAX_IMAGES: usize = 256;

struct Figure {
    asset:   NamedNode,
    /// The issue of an image that is not published; the figure then shows
    /// its caption alone.
    issue:   Option<Diagnostic>,
    caption: String,
    order:   u32,
}

/// The ordered authored figures of one ontology.
pub(super) struct Figures {
    // bounded: at most MAX_FIGURES.
    figures: Vec<Figure>,
}

impl Figures {
    pub async fn read(
        view: &RevisionView,
        ontology: &NamedNode,
        images: &ConfiguredImages,
    ) -> Result<Self> {
        let mut figures = Vec::new();
        let mut rows = view.objects(ontology, "figure").await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(figure) = &row["value"] else {
                bail!("{ontology} ga:figure must be a figure IRI")
            };
            ensure!(
                figures.len() < MAX_FIGURES,
                "{ontology} exceeds {MAX_FIGURES} figures"
            );
            ensure!(
                view.has_type(figure, "Figure").await?,
                "{figure} must be typed ga:Figure"
            );
            let asset = view.node(figure, "asset").await?;
            let issue = if view.has_type(&asset, "BinaryAsset").await? {
                None
            } else {
                Some(images.issue(&asset, ontology))
            };
            let caption = match view
                .optional_by(figure, &NamedNode::new_unchecked(TITLE))
                .await?
            {
                Some(Term::Literal(title))
                    if !title.value().trim().is_empty() &&
                        title.value().len() <= 1024 =>
                {
                    title.value().trim().to_owned()
                },
                _ => bail!("figure {figure} requires a caption dct:title"),
            };
            let order = unsigned(
                &view.optional(figure, "order").await?.ok_or_else(|| {
                    anyhow::anyhow!("figure {figure} requires ga:order")
                })?,
                "figure order",
            )?;
            figures.push(Figure { asset, issue, caption, order });
        }
        figures.sort_by_key(|figure| figure.order);
        ensure!(
            figures
                .windows(2)
                .all(|pair| pair[0].order != pair[1].order),
            "{ontology} has ambiguous figure orders"
        );
        Ok(Self { figures })
    }

    /// The issues of the figures shown without their image.
    pub fn issues(&self) -> Vec<Diagnostic> {
        // bounded: at most MAX_FIGURES.
        self.figures
            .iter()
            .filter_map(|figure| figure.issue.clone())
            .collect()
    }

    /// The chapter fragment showing every figure, placed at `order`.
    pub fn write(
        &self,
        data: &mut Vec<Quad>,
        target: &NamedNode,
        ontology: &NamedNode,
        contribution: &NamedNode,
        order: u32,
    ) {
        if self.figures.is_empty() {
            return;
        }
        let fragment = identity("family-figure-fragment", &[
            target.as_str(),
            ontology.as_str(),
        ]);
        let mut body = String::new();
        for (index, figure) in self.figures.iter().enumerate() {
            let original = format!("figure-{}", index + 1);
            body.push_str(&format!(
                "![{}]({original} \"grapharch:figure\")\n\n",
                Self::escape(&figure.caption)
            ));
            if figure.issue.is_some() {
                continue;
            }
            let reference = identity("family-figure-reference", &[
                fragment.as_str(),
                &original,
            ]);
            data.extend([
                q(&fragment, "reference", reference.clone()),
                q(&fragment, "asset", figure.asset.clone()),
                q(&reference, "type", term("ExternalReference")),
                Quad::new(
                    reference.clone(),
                    NamedNode::new_unchecked(IDENTIFIER),
                    Literal::new_simple_literal(original),
                    oxrdf::GraphName::DefaultGraph,
                ),
                q(
                    &reference,
                    "url",
                    Literal::new_simple_literal(figure.asset.as_str()),
                ),
                q(&reference, "asset", figure.asset.clone()),
            ]);
        }
        data.extend([
            q(
                &identity("family-component", &[
                    target.as_str(),
                    ontology.as_str(),
                ]),
                "fragment",
                fragment.clone(),
            ),
            q(&fragment, "type", term("Fragment")),
            q(&fragment, "subject", ontology.clone()),
            q(
                &fragment,
                "body",
                Literal::new_simple_literal(body),
            ),
            q(
                &fragment,
                "format",
                Literal::new_simple_literal("text/markdown"),
            ),
            q(&fragment, "contribution", contribution.clone()),
            q(&fragment, "order", Literal::from(order)),
        ]);
    }

    /// Markdown image text that reads back as exactly the caption.
    fn escape(caption: &str) -> String {
        let mut escaped = String::with_capacity(caption.len());
        for character in caption
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
        {
            if character.is_ascii_punctuation() {
                escaped.push('\\');
            }
            escaped.push(character);
        }
        escaped
    }
}

/// An image that definitions name and no collector retains.
struct RefusedImage {
    source: String,
    reason: UnresolvedImage,
    /// The path that finds it, when `source` starts at the definitions.
    beside: Option<String>,
}

impl RefusedImage {
    async fn new(
        root: &ImageRoot<'_>,
        source: String,
        reason: UnresolvedImage,
    ) -> Result<Self> {
        let beside = root.beside(&source).await?;
        Ok(Self { source, reason, beside })
    }

    fn issue(&self) -> Diagnostic {
        let issue = self.reason.issue(&self.source);
        match &self.beside {
            Some(path) => {
                issue.suggest(format!(
                    "Write ga:sourcePath \"{path}\": paths start at the \
                     source root, not at the definitions"
                ))
            },
            None => issue,
        }
    }
}

/// The images that the definitions declare with `ga:ImageCollector` uses,
/// with paths from the source root.
#[derive(Default)]
pub(super) struct ConfiguredImages {
    // bounded: at most MAX_IMAGES.
    pub collectors: Vec<Arc<dyn Collector>>,
    /// Each image file's declared asset: canonical paths for a local root,
    /// repository-relative paths for a pinned one.
    // bounded: at most MAX_IMAGES.
    pub files: BTreeMap<PathBuf, NamedNode>,
    /// The declared assets whose file cannot be read, with its path.
    // bounded: at most MAX_IMAGES.
    refused: BTreeMap<NamedNode, RefusedImage>,
}

impl ConfiguredImages {
    pub async fn read(
        view: &RevisionView,
        project: &str,
        root: &ImageRoot<'_>,
    ) -> Result<Self> {
        let mut images = Self::default();
        let mut uses =
            view.objects(&NamedNode::new(project)?, "collector").await?;
        while let Some(row) = uses.next().await? {
            let Term::NamedNode(usage) = &row["value"] else {
                bail!("project ga:collector must be an IRI")
            };
            if view.node(usage, "collectorType").await?.as_str() !=
                IMAGE_COLLECTOR
            {
                continue;
            }
            ensure!(
                images.collectors.len() + images.refused.len() < MAX_IMAGES,
                "definitions exceed {MAX_IMAGES} image collectors"
            );
            let source = view.text(usage, "sourcePath").await?;
            let asset = view.node(usage, "asset").await?;
            let (path, collector): (_, Arc<dyn Collector>) = match &root.base {
                ImageBase::Directory(directory) => {
                    let path = directory.join(&source);
                    let image =
                        match LocalImageFile::new(project, directory, &path)
                            .await
                        {
                            Ok(image) => image,
                            Err(error) => {
                                tracing::warn!(
                                    code = UnresolvedImage::CODE,
                                    "{error:#}"
                                );
                                let reason = LocalImageFile::refusal_of(
                                    directory, &path,
                                )
                                .await;
                                images.refused.insert(
                                    asset,
                                    RefusedImage::new(root, source, reason)
                                        .await?,
                                );
                                continue;
                            },
                        };
                    let image = image.with_asset(usage, asset.clone())?;
                    (
                        async_fs_io::canonicalize(path).await?,
                        Arc::new(image),
                    )
                },
                ImageBase::Pinned(scan) => {
                    let path = PathBuf::from(&source);
                    let plain = path
                        .components()
                        .all(|part| matches!(part, Component::Normal(_)));
                    let found = if plain {
                        scan.find_blob(&path)
                            .await?
                            .ok_or(UnresolvedImage::Missing)
                    } else {
                        Err(UnresolvedImage::Outside)
                    };
                    let image = match found {
                        Ok(blob) => {
                            blob.image_collector(usage.as_str(), asset.clone())?
                        },
                        Err(reason) => {
                            images.refused.insert(
                                asset,
                                RefusedImage::new(root, source, reason).await?,
                            );
                            continue;
                        },
                    };
                    (path, image)
                },
            };
            if let Some(previous) = images.files.insert(path, asset.clone()) {
                ensure!(
                    previous == asset,
                    "image {source} is configured as two assets"
                );
            }
            images.collectors.push(collector);
        }
        Ok(images)
    }

    /// The issue of the chapter of `ontology`, which shows a figure whose
    /// image `asset` is not retained.
    fn issue(&self, asset: &NamedNode, ontology: &NamedNode) -> Diagnostic {
        let mut issue = match self.refused.get(asset) {
            Some(refused) => refused.issue(),
            None if self.files.values().any(|file| file == asset) => {
                UnresolvedImage::NotPublished.issue(asset.as_str())
            },
            None => UnresolvedImage::Undeclared.issue(asset.as_str()),
        };
        issue.reference = ontology.as_str().to_owned();
        issue
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn captions_survive_markdown_image_syntax() {
        let caption = "Figure [draft]: *A* \\ B_c";
        let source = format!("![{}](x)", super::Figures::escape(caption));
        let text: String = pulldown_cmark::Parser::new(&source)
            .filter_map(|event| {
                match event {
                    pulldown_cmark::Event::Text(text) => Some(text.to_string()),
                    _ => None,
                }
            })
            .collect();
        assert_eq!(text, caption);
    }
}
