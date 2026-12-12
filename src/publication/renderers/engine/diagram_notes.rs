//! One interpretation endnote for the diagrams actually included in a document.
use {
    anyhow::Result,
    async_fs_io::AsyncFile as File,
    pulldown_cmark::{CodeBlockKind, Event, Parser, Tag},
    tokio::io::{AsyncWriteExt, BufWriter},
};
pub(in crate::publication::renderers) const ID: &str = "grapharch-diagram-note";
pub(in crate::publication::renderers) const ROUTE: &str = "diagram-notes.html";
pub(in crate::publication::renderers) fn contains(
    body: &str,
    format: &str,
) -> bool {
    format == "text/markdown" && Parser::new_ext(body, crate::publication::core::markdown::options()).any(|event| matches!(event, Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if matches!(info.as_ref(), crate::publication::core::class_diagram_legend::LANGUAGE)))
}
pub(in crate::publication::renderers) fn reference_html() -> &'static str {
    "<sup><a role=\"doc-noteref\" aria-label=\"Diagram interpretation note\" \
     href=\"#grapharch-diagram-note\">[1]</a></sup>"
}
pub(in crate::publication::renderers) fn reference_typst() -> &'static str {
    "#if ga-diagram-note [#align(right)[#text(size: \
     7pt)[#link(label(\"grapharch-diagram-note\"))[Diagram note]]]]\n"
}
pub(in crate::publication::renderers) fn html() -> String {
    format!(
        "<section id=\"{ID}\" role=\"doc-endnotes\" \
         aria-labelledby=\"{ID}-title\"><h2 id=\"{ID}-title\">Diagram \
         interpretation</h2><p>{}</p></section>\n",
        super::markup::html_escape(
            crate::publication::core::class_diagram_legend::LEGEND
        )
    )
}
pub(in crate::publication::renderers) async fn append_html(
    file: &mut BufWriter<File>,
    included: bool,
) -> Result<()> {
    if included {
        file.write_all(html().as_bytes()).await?;
    }
    Ok(())
}
pub(in crate::publication::renderers) async fn append_typst(
    file: &mut BufWriter<File>,
    included: bool,
) -> Result<()> {
    if included {
        file.write_all(
            format!(
                "\n#heading(level: 1, numbering: none)[Diagram \
                 interpretation] <{ID}>\n#text({})\n",
                super::markup::quote(
                    crate::publication::core::class_diagram_legend::LEGEND
                )
            )
            .as_bytes(),
        )
        .await?;
    }
    Ok(())
}
