//! Isolated, source-owned SVG navigation projected from the pinned publication
//! KG.
mod inline;
mod projection;
use {
    super::catalog::{Catalog, Page},
    anyhow::{Result, ensure},
    grapharch_core::image_hints::Viewport,
    grapharch_render_engine::{
        image_data,
        markup::html_escape as esc,
        model::Plan,
    },
    pulldown_cmark::{Event, Tag, TagEnd},
    sha2::{Digest, Sha256},
    std::{collections::BTreeSet, path::Path},
};
#[derive(Clone)]
pub(super) struct Projection {
    pub route:  String,
    pub aspect: String,
    pub width:  f64,
    /// The diagram as inline markup, unless it carries a stylesheet.
    pub inline: Option<inline::InlineSvg>,
}
pub(super) async fn prepare(
    plan: &Plan,
    catalog: &mut Catalog,
    stage: &Path,
) -> Result<Vec<String>> {
    let mut selected = BTreeSet::new(); // bounded: source reference index and 256 selected image assets.
    for key in &catalog.presentations {
        let asset = catalog
            .references
            .get(key)
            .and_then(|value| value.2.as_ref())
            .ok_or_else(|| {
                anyhow::anyhow!("interactive image has no retained asset")
            })?;
        if !catalog.pages.contains_key(asset) {
            // Not published; the page shows its alternative text and
            // reports it.
            continue;
        }
        selected.insert(asset.clone());
        ensure!(
            selected.len() <= super::budget::PROJECTIONS,
            "interactive SVG asset count exceeds budget"
        );
    }
    let mut files = BTreeSet::new();
    let mut total = 0usize;
    for asset in selected {
        let mut context = catalog
            .pages
            .get(&asset)
            .ok_or_else(|| {
                anyhow::anyhow!("interactive SVG asset is not selected")
            })?
            .clone();
        let mime = plan.source.text(&context.id, "format").await?;
        ensure!(
            mime == "image/svg+xml",
            "interactive SVG presentation requires an SVG image"
        );
        let bytes = image_data::read(plan, &context.id, &mime).await?;
        total += bytes.len();
        ensure!(
            total <= grapharch_core::image_assets::MAX_PUBLICATION_IMAGE_BYTES,
            "interactive images exceed total byte budget"
        );
        context.route = "assets/interactive.svg".into();
        let projection = projection::project(&bytes, |value| {
            // An unresolved link is a reported quality issue; the shape
            // stays, without navigation.
            Ok(super::markdown::link(value, &context, catalog)?
                .unwrap_or_else(|| "#".to_owned()))
        })?;
        let digest = hex::encode(Sha256::digest(&projection.bytes));
        let route = format!("assets/interactive-{digest}.svg");
        let inline = inline::InlineSvg::try_new(
            std::str::from_utf8(&projection.bytes)?,
            &format!("ga{}-", &digest[..10]),
            projection.width,
        )?;
        if files.insert(route.clone()) {
            async_fs_io::ensure_dir(stage.join("assets")).await?;
            async_fs_io::write_bytes(
                stage.join(&route),
                (projection.bytes).as_ref(),
            )
            .await?;
        }
        catalog.projections.insert(asset, Projection {
            route,
            aspect: projection.aspect,
            width: projection.width,
            inline,
        });
    }
    Ok(files.into_iter().collect())
}
pub(super) fn replace<'a>(
    events: &mut [Event<'a>],
    index: usize,
    projection: Option<&Projection>,
    path: &str,
    hints: &grapharch_core::image_hints::ImageHints,
    page_prefix: &str,
) -> Result<Option<Event<'a>>> {
    let title = hints.title.as_deref();
    let scheme = hints.color_scheme;
    let mut alt = String::new();
    let mut end = None;
    for (relative, event) in events[index + 1..].iter().enumerate() {
        match event {
            Event::End(TagEnd::Image) => {
                end = Some(index + 1 + relative);
                break;
            },
            Event::Text(text) | Event::Code(text) => alt.push_str(text),
            Event::SoftBreak | Event::HardBreak => alt.push(' '),
            _ => {},
        }
    }
    ensure!(
        alt.len() <= 1024 && (projection.is_none() || !alt.trim().is_empty()),
        "interactive SVG requires nonempty alternative text of at most 1024 \
         bytes"
    );
    let end = end.ok_or_else(|| anyhow::anyhow!("unclosed SVG image"))?;
    let paragraph = index.saturating_sub(1)..=end + 1;
    if hints.page_lead {
        ensure!(
            projection.is_some() &&
                matches!(
                    events.get(*paragraph.start()),
                    Some(Event::Start(Tag::Paragraph))
                ) &&
                matches!(
                    events.get(*paragraph.end()),
                    Some(Event::End(TagEnd::Paragraph))
                ),
            "page lead requires a standalone interactive SVG"
        );
    }
    let title = title
        .map(|value| format!(" title=\"{}\"", esc(value)))
        .unwrap_or_default();
    let scheme = scheme.map(|scheme| {
        match scheme {
            grapharch_core::image_hints::ColorScheme::Light => "light",
            grapharch_core::image_hints::ColorScheme::Dark => "dark",
        }
    });
    let mut attributes = scheme
        .map(|value| format!(" data-image-scheme=\"{value}\""))
        .unwrap_or_default();
    if let Some(viewport) = hints.viewport {
        attributes.push_str(match viewport {
            Viewport::Wide => " data-image-viewport=\"wide\"",
            Viewport::Narrow => " data-image-viewport=\"narrow\"",
        });
    }
    let size = if hints.page_lead {
        format!(
            "width:{}px",
            projection.expect("validated lead diagram").width
        )
    } else {
        [
            hints
                .width
                .as_ref()
                .map(|width| format!("width:{};max-width:100%", width.css())),
            hints
                .height
                .as_ref()
                .map(|height| format!("height:{}", height.css())),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(";")
    };
    let html = match projection {
        Some(Projection { inline: Some(svg), .. }) => {
            let size = if size.is_empty() {
                format!("max-width:{}px", svg.width)
            } else {
                size
            };
            format!(
                "<span class=\"inline-svg-frame\" style=\"{}\"{}{}>{}</span>",
                esc(&size),
                attributes,
                title,
                svg.html(&alt, page_prefix)?
            )
        },
        Some(projection) => {
            format!(
                "<span class=\"interactive-svg-frame\" \
                 style=\"aspect-ratio:{}{}\"{}><object \
                 class=\"interactive-svg\" type=\"image/svg+xml\" data=\"{}\" \
                 aria-label=\"{}\" \
                 style=\"display:block;width:100%;height:100%;color-scheme:\
                 inherit\"{}><a href=\"{}\">{}</a></object></span>",
                esc(&projection.aspect),
                if size.is_empty() {
                    String::new()
                } else {
                    format!(";{}", esc(&size))
                },
                attributes,
                esc(path),
                esc(&alt),
                title,
                esc(path),
                esc(&alt)
            )
        },
        None => {
            format!(
                "<img class=\"image-color-variant\"{} src=\"{}\" \
                 alt=\"{}\"{}{}>",
                attributes,
                esc(path),
                esc(&alt),
                title,
                if size.is_empty() {
                    String::new()
                } else {
                    format!(" style=\"{}\"", esc(&size))
                }
            )
        },
    };
    if hints.page_lead {
        for event in &mut events[paragraph] {
            *event = Event::Text("".into());
        }
        return Ok(Some(Event::Html(
            format!(
                "<div class=\"page-lead-diagram\" tabindex=\"0\" \
                 role=\"region\" aria-label=\"{}\">{html}</div>",
                esc(&alt),
            )
            .into(),
        )));
    }
    events[index] = Event::InlineHtml(html.into());
    for event in &mut events[index + 1..=end] {
        *event = Event::InlineHtml("".into());
    }
    Ok(None)
}
pub(super) fn path(page: &Page, projection: &Projection) -> String {
    format!(
        "{}{}",
        "../".repeat(page.route.matches('/').count()),
        projection.route
    )
}
