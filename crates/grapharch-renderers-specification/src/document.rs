//! Standards-style HTML. Content and publication identity come from the pinned
//! graph; this renderer owns document structure, numbering and presentation.

use {
    super::{
        native,
        outline::{Outline, markdown_html},
        pages,
        search_metadata::SearchMetadata,
        toc::{markdown, toc},
    },
    anyhow::Result,
    async_fs_io::AsyncFile as File,
    grapharch_core::{
        diagnostics::Diagnostic,
        native_html::{
            Links,
            {self},
        },
    },
    grapharch_render_engine::{
        appendix::code_language,
        content::Entries,
        identity::metadata,
        markup::{html_escape, structural_heading},
        model::Plan,
        page_route::PageRoute,
        unofficial_copy::UnofficialCopy,
    },
    std::path::Path,
    tokio::io::{AsyncWriteExt, BufWriter},
};

pub const STYLE: &str = const_format::concatcp!(
    include_str!("style.css"),
    grapharch_render_engine::shared_assets::ONTOLOGY_CARD_CSS
);

pub async fn write(
    plan: &Plan,
    stage: &Path,
) -> Result<(Vec<Diagnostic>, Vec<String>)> {
    // Validate publication identity before emitting any visible generation.
    let header = metadata::header(plan).await?;
    let mut files = Vec::new();
    let search_head = match SearchMetadata::read(plan).await? {
        Some(mut metadata) => {
            let head = metadata
                .page(
                    stage,
                    &mut files,
                    &plan.title,
                    &plan.title,
                    &PageRoute::Home,
                )
                .await?;
            metadata.finish(stage, &mut files).await?;
            head
        },
        None => String::new(),
    };
    let mut file =
        BufWriter::new(File::create(stage.join("index.html")).await?);
    file.write_all(
        format!(
            "<!doctype html>\n<html lang=\"en\"><head><meta \
             charset=\"utf-8\"><meta name=\"viewport\" \
             content=\"width=device-width,initial-scale=1\"><title>{}</\
             title><link rel=\"stylesheet\" href=\"style.css\"><link \
             rel=\"icon\" href=\"data:,\"><meta name=\"grapharch-revision\" \
             content=\"{}\">{search_head}</head><body class=\"specification\" \
             style=\"--authority-color:{}\"><a class=\"skip-link\" \
             href=\"#document\">Skip to document</a>{}\n",
            html_escape(&plan.title),
            html_escape(plan.revision.as_str()),
            header.color,
            plan.site_bar
                .as_ref()
                .map(|bar| bar.html(""))
                .unwrap_or_default()
        )
        .as_bytes(),
    )
    .await?;
    let copy = UnofficialCopy::read(plan).await?;
    file.write_all(
        format!(
            "<main id=\"document\">{}{}",
            copy.map(|copy| copy.html(None)).unwrap_or_default(),
            header.html
        )
        .as_bytes(),
    )
    .await?;
    let mut diagrams = false;
    let mut entries = Entries::new(plan).await?;
    let mut outline =
        Outline::document(plan.profile_flag("w3cFrontMatter").await?);
    let mut open = false;
    let mut navigation = false;
    let mut diagnostics = Vec::new();
    while let Some(entry) = entries.next(plan).await? {
        diagrams |= grapharch_render_engine::diagram_notes::contains(
            &entry.body,
            &entry.format,
        );
        if entry.first {
            if open {
                file.write_all(b"</section>\n").await?;
            }
            let label =
                outline.component(&entry.kind, &entry.title, entry.depth)?;
            if !navigation &&
                !matches!(entry.kind.as_str(), "abstract" | "status")
            {
                diagnostics = toc(&mut file, plan).await?;
                navigation = true;
            }
            let id = plan.anchor(&entry.placement, None);
            let search_kind = pages::kind(&entry, plan).await?;
            file.write_all(
                format!(
                    "<section id=\"{id}\" \
                     data-search-kind=\"{search_kind}\">{}\n",
                    structural_heading(entry.depth + 1, &label, &id)
                )
                .as_bytes(),
            )
            .await?;
            open = true;
        }
        let anchor = plan.anchor(&entry.placement, Some(&entry.fragment));
        for alias in native::aliases(&entry, plan).await? {
            file.write_all(
                format!("<span id=\"{}\"></span>", html_escape(&alias))
                    .as_bytes(),
            )
            .await?;
        }
        let body = if entry.format == "text/html" {
            native_html::read(
                &entry.body,
                Links::Publication(&plan.targets),
                &mut |depth| outline.heading_number(depth),
            )?
            .html
        } else if let Some(markdown) = markdown(&entry, plan, &anchor).await? {
            markdown_html(&markdown, &mut outline)?
        } else {
            grapharch_render_engine::code::html(
                &entry.body,
                code_language(&entry.format)?,
            )?
        };
        file.write_all(
            format!(
                "<div class=\"fragment\" id=\"{anchor}\" data-fragment=\"{}\" \
                 data-format=\"{}\">{body}</div>\n",
                html_escape(entry.fragment.as_str()),
                html_escape(&entry.format)
            )
            .as_bytes(),
        )
        .await?;
    }
    outline.finish()?;
    if open {
        file.write_all(b"</section>\n").await?;
    }
    if !navigation {
        diagnostics = toc(&mut file, plan).await?;
    }
    if !plan.quality.is_empty() {
        let title = outline.component("appendix", "Quality issues", 1)?;
        grapharch_render_engine::quality::html_titled(
            &mut file,
            &plan.quality,
            &title,
            &plan.quality_evidence,
        )
        .await?;
    }
    if !diagnostics.is_empty() {
        file.write_all(b"<section id=\"publication-diagnostics\"><h2>Publication diagnostics</h2><p>This draft contains unresolved documentation errors.</p><ol>").await?;
        for error in &diagnostics {
            file.write_all(
                format!(
                    "<li><strong>{}</strong>: {} <code>{}</code></li>",
                    html_escape(&error.code),
                    html_escape(&error.message),
                    html_escape(&error.reference)
                )
                .as_bytes(),
            )
            .await?;
        }
        file.write_all(b"</ol></section>").await?;
    }
    plan.provenance
        .html(
            &mut file,
            &outline.component("appendix", "Document provenance", 1)?,
        )
        .await?;
    grapharch_render_engine::diagram_notes::append_html(&mut file, diagrams)
        .await?;
    file.write_all(super::shared_assets::SEARCH_HTML.as_bytes())
        .await?;
    file.write_all(
        format!(
            "<footer>{}</footer>",
            grapharch_render_engine::credit::html()
        )
        .as_bytes(),
    )
    .await?;
    file.write_all(b"</main><div id=\"toc-resizer\" class=\"toc-resizer\" role=\"separator\" aria-label=\"Resize table of contents\" aria-controls=\"toc\" aria-orientation=\"vertical\" tabindex=\"0\" title=\"Drag or use arrow keys to resize; double-click to reset\" hidden></div><script>").await?;
    file.write_all(super::shared_assets::SIDEBAR_JS.as_bytes())
        .await?;
    file.write_all(b"</script></body></html>\n").await?;
    file.flush().await?;
    diagnostics.extend(plan.quality.clone());
    Ok((diagnostics, files))
}
