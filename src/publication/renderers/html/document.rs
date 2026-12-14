//! The one HTML document of an HTML renderer target: every entry of the
//! shared content, then the quality, provenance and diagram appendices.
use {
    super::page,
    crate::publication::{
        core::diagnostics::Diagnostic,
        renderers::engine::{
            appendix,
            content::Entries,
            diagram_notes,
            markup::Markdown,
            model::Plan,
            quality,
        },
    },
    anyhow::{Result, ensure},
    async_fs_io::AsyncFile as File,
    std::path::Path,
    tokio::io::{AsyncWriteExt, BufWriter},
};

pub(in crate::publication::renderers) async fn write(
    plan: &Plan,
    stage: &Path,
) -> Result<Vec<Diagnostic>> {
    ensure!(
        plan.is_html(),
        "HTML renderer target {} does not write HTML",
        plan.target
    );
    let mut file =
        BufWriter::new(File::create(stage.join("index.html")).await?);
    page::begin(&mut file, plan).await?;
    let mut diagrams = false;
    let mut entries = Entries::new(plan).await?;
    let mut previous = None;
    while let Some(entry) = entries.next(plan).await? {
        diagrams |= diagram_notes::contains(&entry.body, &entry.format);
        if entry.first && previous.is_some() {
            page::close(&mut file).await?;
        }
        let anchor = plan.anchor(&entry.placement, Some(&entry.fragment));
        let markdown = if entry.format == "text/markdown" {
            Some(
                Markdown::parse(
                    &entry.body,
                    plan,
                    &anchor,
                    &entry.fragment,
                    entry.depth,
                )
                .await?,
            )
        } else {
            None
        };
        page::entry(
            &mut file,
            plan,
            &entry,
            &anchor,
            markdown.as_ref(),
            entries.appendix,
        )
        .await?;
        previous = Some(entry.placement.clone());
    }
    if previous.is_some() {
        page::close(&mut file).await?;
    }
    let title = format!(
        "{}. Quality issues",
        appendix::letter(entries.appendix + 1)
    );
    quality::html_titled(
        &mut file,
        &plan.quality,
        &title,
        &plan.quality_evidence,
    )
    .await?;
    let count = entries.appendix + u32::from(!plan.quality.is_empty());
    plan.provenance
        .html(
            &mut file,
            &format!(
                "{}. Document provenance",
                appendix::letter(count + 1)
            ),
        )
        .await?;
    diagram_notes::append_html(&mut file, diagrams).await?;
    page::end(&mut file, false).await?;
    file.flush().await?;
    Ok(plan.quality.clone())
}
